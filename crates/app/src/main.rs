//! Chrono Windows dashboard.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod activity;
mod apps;
mod charts;
mod desktop;
mod home;
mod lifecycle;
mod live;
mod motion;
mod overview;
mod settings;
mod updates;
mod window;
mod generated {
    #![allow(missing_docs, clippy::all, clippy::unwrap_used, clippy::expect_used)]
    slint::include_modules!();
}
use generated::{AppRow, OverviewWindow};
use overview::Request;
use slint::{ComponentHandle, Image, Model, Rgba8Pixel, SharedPixelBuffer};
use std::{cell::Cell, rc::Rc, sync::mpsc};

fn patch<T: Clone + PartialEq + 'static>(
    model: slint::ModelRc<T>,
    values: &[T],
    reset: impl FnOnce(slint::ModelRc<T>),
) {
    use slint::Model;
    if model.row_count() != values.len() {
        reset(Rc::new(slint::VecModel::from(values.to_vec())).into());
        return;
    }
    for (i, value) in values.iter().enumerate() {
        if model.row_data(i).as_ref() != Some(value) {
            model.set_row_data(i, value.clone());
        }
    }
}

fn app_row(a: overview::Row) -> AppRow {
    AppRow {
        path: a.path.into(),
        icon: icon(a.icon.as_ref()),
        initial: a.name.chars().take(1).collect::<String>().into(),
        name: a.name.into(),
        time: a.time.into(),
        fraction: a.fraction,
        percent: format!("{:.1}%", 100. * a.fraction).into(),
    }
}
enum Job {
    Shutdown,
    ClearHistory,
    Release,
    Home(home::Edit),
    Poll(bool),
    Overview(Request, bool),
    Day(usize, u64),
    List(Request, String, i32, u64),
    Detail(Request, String, bool),
    Icon(usize, String),
}

fn icon(bytes: Option<&screentime_core::AppIcon>) -> Image {
    bytes
        .map(|pixels| {
            Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                pixels, 32, 32,
            ))
        })
        .unwrap_or_default()
}

fn main() -> anyhow::Result<()> {
    use clap::Parser;
    let options = live::Options::parse();
    let path = options
        .db
        .unwrap_or_else(screentime_storage::default_db_path);
    let path = std::path::absolute(path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let clock = live::Clock::new(options.demo)?;
    use screentime_daemon::instance::{Instance, Request as Activation};
    let request = if options.on_top {
        Activation::Top
    } else if options.widget {
        Activation::Widget
    } else {
        Activation::Open
    };
    let Some(instance) = Instance::acquire(&path, options.demo, request)? else {
        return Ok(());
    };
    if std::env::var_os("SLINT_BACKEND").is_none() {
        slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select()?;
    }
    let today = clock.now();
    let initial = Request {
        period: 2,
        at: today,
        today,
        mask: 1,
        direction: 0,
        revision: 0,
    };
    let ui = OverviewWindow::new()?;
    motion::install(&ui);
    ui.set_demo(options.demo);
    settings::install(&ui, &path, options.light, options.widget, options.on_top)?;
    if !options.demo && options.run_for.is_none() {
        updates::install(&ui, &path, options.widget);
    }
    if let Ok(size) = std::env::var("CHRONO_PREVIEW_SIZE") {
        if let Some((w, h)) = size.split_once('x') {
            ui.window()
                .set_size(slint::PhysicalSize::new(w.parse()?, h.parse()?));
        }
    }
    let selection = Rc::new(Cell::new(initial));
    let (send, receive) = mpsc::channel::<Job>();
    let folder = path.parent().map(std::path::Path::to_owned);
    ui.on_open_folder(move || {
        if let Some(dir) = folder.as_ref().filter(|p| p.is_dir()) {
            let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
        }
    });
    let tx = send.clone();
    let weak = ui.as_weak();
    ui.on_clear_history(move || {
        let Some(ui) = weak.upgrade() else { return };
        if ui.get_demo() || ui.get_managing() {
            return;
        }
        ui.invoke_command(0, false);
        if ui.get_connected() {
            ui.invoke_warn("Stop tracking first.".into());
            return;
        }
        ui.set_managing(tx.send(Job::ClearHistory).is_ok());
    });
    let refresh = send.clone();
    let list_version = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let worker_version = list_version.clone();
    let day_version = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let worker_day = day_version.clone();
    let weak = ui.as_weak();

    let instance_timer = lifecycle::install(&ui, &path, instance, send.clone(), options.run_for);
    let worker = std::thread::Builder::new()
        .name("analytics".into())
        .spawn(move || {
            let mut home = home::Home::new(&path);
            let mut source = live::Source::default();
            let mut anchor = initial;
            let mut snapshot = overview::Snapshot::default();
            let mut calendar = activity::Calendar::default();
            let mut catalog = apps::Catalog::default();
            while let Ok(job) = receive.recv() {
                let (q, live_update) = match job {
                    Job::Shutdown => break,
                    Job::Release | Job::ClearHistory => {
                        if matches!(job, Job::ClearHistory) {
                            source = Default::default();
                            let ok = screentime_storage::clear_history(&path).is_ok();
                            let _ = weak.upgrade_in_event_loop(move |ui| {
                                ui.set_managing(false);
                                let message = if ok {
                                    "History cleared."
                                } else {
                                    "Could not clear history. Check the database and stop tracking."
                                };
                                ui.invoke_warn(message.into());
                            });
                            let _ = refresh.send(Job::Poll(true));
                        }
                        home.invalidate();
                        snapshot = Default::default();
                        calendar = Default::default();
                        catalog = Default::default();
                        source.invalidate();
                        continue;
                    }
                    Job::Poll(full) => {
                        anchor.today = clock.now();
                        if !full {
                            let stats = source.daily(&path, anchor);
                            let _ = weak.upgrade_in_event_loop(move |ui| {
                                ui.set_checking(false);
                                if let Some(stats) = stats {
                                    ui.set_today_stats(stats);
                                }
                            });
                            continue;
                        }
                        let size = path
                            .metadata()
                            .map(|m| {
                                let mut wal = path.as_os_str().to_owned();
                                wal.push("-wal");
                                let bytes = m.len() + std::fs::metadata(wal).map_or(0, |f| f.len());
                                format!("{:.2} MiB including WAL", bytes as f64 / 1_048_576.0)
                            })
                            .unwrap_or_else(|_| "Unavailable".into());
                        let result = source.check(&path, anchor.today, true);
                        let changed = matches!(result, Ok(true));
                        let freshness = source.freshness(anchor.today);
                        let zone_warning = source.zone_warning;
                        let error = if result.is_err() {
                            source = live::Source::default();
                            if !path.exists() {
                                "Waiting for database"
                            } else {
                                "Database unavailable"
                            }
                        } else {
                            ""
                        };
                        if changed {
                            home.invalidate();
                            snapshot = Default::default();
                            calendar = Default::default();
                            catalog = Default::default();
                        }
                        let _ = weak.upgrade_in_event_loop(move |ui| {
                            ui.set_checking(false);
                            if zone_warning && !ui.get_zone_warning() {
                                ui.invoke_warn(
                                    "Time zone changed or unavailable. See Data & privacy.".into(),
                                );
                            }
                            ui.set_zone_warning(zone_warning);
                            ui.set_data_size(size.into());
                            ui.set_database_error(error.into());
                            ui.set_freshness(freshness.into());
                            if changed {
                                ui.invoke_refresh_data();
                            }
                            if !error.is_empty() {
                                ui.set_today_stats(generated::Summary {
                                    previous: error.into(),
                                    ..Default::default()
                                });
                            }
                        });
                        continue;
                    }
                    Job::Overview(q, refresh) => (q, refresh),
                    Job::Home(edit) => {
                        let data = source
                            .reader
                            .as_ref()
                            .and_then(|db| home.apply(db, anchor, edit).ok());
                        if data.is_none() {
                            source.invalidate();
                        }
                        let _ = weak.upgrade_in_event_loop(move |ui| {
                            ui.set_home_problem(data.is_none());
                            if let Some(data) = data {
                                home::present(&ui, data);
                                ui.set_home_ready(true);
                            }
                        });
                        continue;
                    }
                    Job::Day(index, version) => {
                        use std::sync::atomic::Ordering;
                        if worker_day.load(Ordering::Relaxed) != version {
                            continue;
                        }
                        let result = source
                            .reader
                            .as_ref()
                            .and_then(|db| calendar.load(db, anchor.today, index).ok());
                        if result.is_none() {
                            source.invalidate();
                        }
                        let latest = worker_day.clone();
                        let _ = weak.upgrade_in_event_loop(move |ui| {
                            if latest.load(Ordering::Relaxed) != version {
                                return;
                            }
                            ui.set_day_busy(false);
                            ui.set_day_problem(result.is_none());
                            if let Some(day) = result {
                                activity::present(&ui, day);
                            }
                        });
                        continue;
                    }
                    Job::List(q, query, sort, id) => {
                        use std::sync::atomic::Ordering;
                        if worker_version.load(Ordering::Relaxed) != id {
                            continue;
                        }
                        let data = catalog.list(&snapshot, q, &query, sort).ok();
                        let version = worker_version.clone();
                        let _ = weak.upgrade_in_event_loop(move |ui| {
                            if ui.get_revision() != q.revision as i32
                                || version.load(Ordering::Relaxed) != id
                            {
                                return;
                            }
                            ui.set_busy(false);
                            let Some(entries) = data else {
                                ui.set_problem(true);
                                return;
                            };
                            let rows: Vec<_> = entries
                                .into_iter()
                                .enumerate()
                                .map(|(i, stats)| {
                                    use slint::Model;
                                    let icon = ui
                                        .get_catalog()
                                        .row_data(i)
                                        .filter(|r| r.stats.path == stats.path)
                                        .map(|r| r.icon)
                                        .unwrap_or_default();
                                    generated::AppItem { stats, icon }
                                })
                                .collect();
                            patch(ui.get_catalog(), &rows, |m| ui.set_catalog(m));
                        });
                        continue;
                    }
                    Job::Icon(index, path) => {
                        let id = screentime_core::AppId::from_raw_path(&path);
                        let Some(bytes) = source
                            .reader
                            .as_ref()
                            .and_then(|db| db.icon(&id).ok().flatten())
                        else {
                            continue;
                        };
                        let _ = weak.upgrade_in_event_loop(move |ui| {
                            use slint::Model;
                            let model = ui.get_catalog();
                            if let Some(mut row) = model.row_data(index) {
                                if row.stats.path.as_str() == path {
                                    row.icon = icon(Some(&bytes));
                                    model.set_row_data(index, row);
                                }
                            }
                        });
                        continue;
                    }
                    Job::Detail(q, path, refresh) => {
                        let result = apps::detail(&snapshot, q, &path);
                        let _ = weak.upgrade_in_event_loop(move |ui| {
                            if ui.get_revision() != q.revision as i32 {
                                return;
                            }
                            if refresh
                                && (!ui.get_drawer() || ui.get_detail().stats.path.as_str() != path)
                            {
                                return;
                            }
                            if let Ok((data, points)) = result {
                                ui.set_detail(data);
                                ui.set_samples(points.as_slice().into());
                                ui.set_drawer(true);
                            } else {
                                ui.set_problem(true)
                            }
                        });
                        continue;
                    }
                };
                let result = (|| -> anyhow::Result<_> {
                    overview::load(
                        source
                            .reader
                            .as_ref()
                            .ok_or_else(|| anyhow::anyhow!("No reader"))?,
                        q,
                        &mut snapshot,
                    )
                })();
                if result.is_err() {
                    source.invalidate();
                }
                let weak = weak.clone();
                if slint::invoke_from_event_loop(move || {
                    let Some(ui) = weak.upgrade() else { return };
                    if ui.get_revision() != q.revision as i32 {
                        return;
                    }
                    let refresh_apps = ui.get_loading();
                    ui.set_loading(false);
                    match result {
                        Ok(data) => {
                            ui.set_problem(false);
                            if refresh_apps {
                                let direction = if ui.get_period() != q.period as i32 {
                                    0
                                } else {
                                    q.direction
                                };
                                ui.set_direction(direction);
                                ui.set_page(ui.get_page() + 1);
                            }
                            ui.set_summary(data.summary);
                            ui.set_period(q.period as i32);
                            patch(ui.get_bars(), &data.bars, |m| ui.set_bars(m));
                            let ticks: Vec<slint::SharedString> =
                                data.ticks.into_iter().map(Into::into).collect();
                            patch(ui.get_ticks(), &ticks, |m| ui.set_ticks(m));
                            if !refresh_apps && !live_update {
                                return;
                            }
                            let apps: Vec<_> = data.apps.into_iter().map(app_row).collect();
                            patch(ui.get_apps(), &apps, |m| ui.set_apps(m));
                            ui.invoke_reload();
                            if ui.get_drawer() && live_update {
                                if ui.get_bars().row_count() == 0 {
                                    ui.set_drawer(false);
                                } else {
                                    ui.invoke_inspect(ui.get_detail().stats.path, true);
                                }
                            }
                        }
                        Err(_) => ui.set_problem(true),
                    }
                })
                .is_err()
                {
                    break;
                }
            }
        })?;
    let weak = ui.as_weak();
    ui.set_reports(Rc::new(slint::VecModel::from(vec![generated::Report::default(); 5])).into());
    let timer = live::schedule(&ui, send.clone(), selection.clone(), clock);
    let tx = send.clone();
    ui.on_edit_home(move |op, a, b| {
        use home::Edit;
        let i = a as usize;
        let edit = match op {
            1 => Edit::Toggle(i),
            2 => Edit::Move(i, b as usize),
            3 => Edit::Period(i, b as usize),
            4 => Edit::Resize(i, b),
            5 => Edit::Reset,
            _ => Edit::Load,
        };
        let _ = tx.send(Job::Home(edit));
    });

    let tx = send.clone();
    let sel = selection.clone();
    ui.on_list_apps(move |text, sort| {
        let id = list_version.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let _ = tx.send(Job::List(sel.get(), text.to_string(), sort, id));
    });
    let tx = send.clone();
    let sel = selection.clone();
    ui.on_inspect(move |path, refresh| {
        let _ = tx.send(Job::Detail(sel.get(), path.to_string(), refresh));
    });
    let tx = send.clone();
    ui.on_fetch_icon(move |index, path| {
        let _ = tx.send(Job::Icon(index as usize, path.to_string()));
    });
    let tx = send.clone();
    ui.on_select_day(move |day| {
        let id = day_version.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let _ = tx.send(Job::Day(day as usize, id));
    });
    let shutdown = send.clone();
    ui.on_action(move |action| {
        let Some(ui) = weak.upgrade() else { return };
        let mut q = selection.get();
        if q.navigate(action).is_err() {
            ui.set_problem(true);
            return;
        }
        selection.set(q);
        ui.set_revision(q.revision as i32);
        if !(10..=25).contains(&action) {
            ui.set_loading(true);
        }
        if send.send(Job::Overview(q, false)).is_err() {
            ui.set_problem(true);
            ui.set_loading(false);
        }
    });
    ui.set_view(ui.get_launch_page());
    if !options.widget {
        ui.show()?;
        ui.invoke_restore_window();
        ui.invoke_command(0, false);
        if !options.demo && ui.get_tracking_choice() == 1 && !ui.get_connected() {
            ui.invoke_manage("start".into());
        }
    }
    ui.invoke_poll();
    slint::run_event_loop()?;
    instance_timer.stop();
    timer.stop();
    let _ = shutdown.send(Job::Shutdown);
    drop(ui);
    worker
        .join()
        .map_err(|_| anyhow::anyhow!("Analytics worker failed"))?;
    Ok(())
}
