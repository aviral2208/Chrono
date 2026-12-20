//! Chrono desktop preview.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod activity;
mod apps;
mod charts;
mod home;
mod motion;
mod overview;
mod generated {
    #![allow(missing_docs, clippy::all, clippy::unwrap_used, clippy::expect_used)]
    slint::include_modules!();
}
use generated::{AppRow, OverviewWindow};
use overview::Request;
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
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
    Home(home::Edit),
    Overview(Request),
    Day(usize, u64),
    List(Request, String, i32, u64),
    Detail(Request, String),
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
    let mut args = std::env::args_os().skip(1);
    anyhow::ensure!(
        args.next().as_deref() == Some(std::ffi::OsStr::new("--db")),
        "Specify --db <seeded file>"
    );
    let path = std::path::PathBuf::from(
        args.next()
            .ok_or_else(|| anyhow::anyhow!("Missing demo path"))?,
    );
    if std::env::var_os("SLINT_BACKEND").is_none() {
        slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select()?;
    }
    let today = "2026-12-19T17:35:00+05:30".parse()?;
    let initial = Request {
        period: 2,
        at: today,
        today,
        mask: 1,
        direction: 0,
        revision: 0,
    };
    let flags: Vec<_> = args.collect();
    let light = flags.iter().any(|arg| arg == "--light");
    if flags.iter().any(|arg| arg == "--widget") {
        use slint::winit_030::WinitWindowAccessor;
        let stats = overview::load(
            &screentime_storage::Reader::open(&path)?,
            Request {
                period: 1,
                ..initial
            },
            &mut overview::Snapshot::default(),
        )?
        .summary;
        let widget = generated::WidgetWindow::new()?;
        widget.set_stats(stats);
        widget.set_light(light);
        widget.set_pinned(flags.iter().any(|arg| arg == "--on-top"));
        let weak = widget.as_weak();
        widget.on_drag(move || {
            if let Some(view) = weak.upgrade() {
                let _ = view.window().with_winit_window(|w| w.drag_window());
            }
        });
        let weak = widget.as_weak();
        widget.on_dismiss(move || {
            if let Some(view) = weak.upgrade() {
                let _ = view.hide();
            }
        });
        widget.run()?;
        return Ok(());
    }
    let ui = OverviewWindow::new()?;
    motion::install(&ui);
    if light {
        ui.set_dark(false);
    }
    if let Ok(size) = std::env::var("CHRONO_PREVIEW_SIZE") {
        if let Some((w, h)) = size.split_once('x') {
            ui.window()
                .set_size(slint::PhysicalSize::new(w.parse()?, h.parse()?));
        }
    }
    let selection = Rc::new(Cell::new(initial));
    let (send, receive) = mpsc::channel::<Job>();
    let list_version = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let worker_version = list_version.clone();
    let day_version = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let worker_day = day_version.clone();
    let weak = ui.as_weak();

    let worker = std::thread::Builder::new()
        .name("analytics".into())
        .spawn(move || {
            let mut home = home::Home::new(&path);
            let mut reader: Option<screentime_storage::Reader> = None;
            let mut snapshot = overview::Snapshot::default();
            let mut calendar = activity::Calendar::default();
            let mut catalog = apps::Catalog::default();
            while let Ok(job) = receive.recv() {
                let q = match job {
                    Job::Overview(q) => q,
                    Job::Home(edit) => {
                        if reader.is_none() {
                            reader = screentime_storage::Reader::open(&path).ok();
                        }
                        let data = reader
                            .as_ref()
                            .and_then(|db| home.apply(db, initial, edit).ok());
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
                        if reader.is_none() {
                            reader = screentime_storage::Reader::open(&path).ok();
                        }
                        let result = reader
                            .as_ref()
                            .and_then(|db| calendar.load(db, today, index).ok());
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
                        let Some(bytes) =
                            reader.as_ref().and_then(|db| db.icon(&id).ok().flatten())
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
                    Job::Detail(q, path) => {
                        let result = apps::detail(&snapshot, q, &path);
                        let _ = weak.upgrade_in_event_loop(move |ui| {
                            if ui.get_revision() != q.revision as i32 {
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
                    if reader.is_none() {
                        reader = Some(screentime_storage::Reader::open(&path)?);
                    }
                    overview::load(
                        reader
                            .as_ref()
                            .ok_or_else(|| anyhow::anyhow!("No reader"))?,
                        q,
                        &mut snapshot,
                    )
                })();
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
                            if !refresh_apps {
                                return;
                            }
                            let apps: Vec<_> = data.apps.into_iter().map(app_row).collect();
                            patch(ui.get_apps(), &apps, |m| ui.set_apps(m));
                            ui.invoke_reload();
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
    send.send(Job::Home(home::Edit::Load))?;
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
    send.send(Job::Overview(selection.get()))?;
    let tx = send.clone();
    let sel = selection.clone();
    ui.on_list_apps(move |text, sort| {
        let id = list_version.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let _ = tx.send(Job::List(sel.get(), text.to_string(), sort, id));
    });
    let tx = send.clone();
    let sel = selection.clone();
    ui.on_inspect(move |path| {
        let _ = tx.send(Job::Detail(sel.get(), path.to_string()));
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
        if send.send(Job::Overview(q)).is_err() {
            ui.set_problem(true);
            ui.set_loading(false);
        }
    });
    ui.run()?;
    drop(ui);
    worker
        .join()
        .map_err(|_| anyhow::anyhow!("Analytics worker failed"))?;
    Ok(())
}
