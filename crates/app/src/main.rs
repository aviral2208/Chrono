//! Chrono desktop overview.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod charts;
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
    let ui = OverviewWindow::new()?;
    motion::install(&ui);
    if args.any(|arg| arg == "--light") {
        ui.set_dark(false);
    }
    if let Ok(size) = std::env::var("CHRONO_PREVIEW_SIZE") {
        if let Some((w, h)) = size.split_once('x') {
            ui.window()
                .set_size(slint::PhysicalSize::new(w.parse()?, h.parse()?));
        }
    }
    let today = "2026-12-19T17:35:00+05:30".parse()?;
    let selection = Rc::new(Cell::new(Request {
        period: 2,
        at: today,
        today,
        mask: 1,
        direction: 0,
        revision: 0,
    }));
    let (send, receive) = mpsc::channel::<Request>();
    let weak = ui.as_weak();
    std::thread::Builder::new()
        .name("overview".into())
        .spawn(move || {
            let mut reader = None;
            let mut snapshot = overview::Snapshot::default();
            while let Ok(first) = receive.recv() {
                let q = receive.try_iter().last().unwrap_or(first);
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
                            let apps: Vec<_> = data
                                .apps
                                .into_iter()
                                .map(|a| AppRow {
                                    icon: a
                                        .icon
                                        .map(|bytes| {
                                            Image::from_rgba8(
                                                SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                                                    &bytes, 32, 32,
                                                ),
                                            )
                                        })
                                        .unwrap_or_default(),
                                    initial: a.name.chars().take(1).collect::<String>().into(),
                                    name: a.name.into(),
                                    time: a.time.into(),
                                    fraction: a.fraction,
                                    percent: format!("{:.1}%", 100. * a.fraction).into(),
                                })
                                .collect();
                            patch(ui.get_apps(), &apps, |m| ui.set_apps(m));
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
    send.send(selection.get())?;
    ui.on_action(move |action| {
        let Some(ui) = weak.upgrade() else { return };
        let mut q = selection.get();
        if q.navigate(action).is_err() {
            ui.set_problem(true);
            return;
        }
        selection.set(q);
        ui.set_revision(q.revision as i32);
        if action < 10 {
            ui.set_loading(true);
        }
        if send.send(q).is_err() {
            ui.set_problem(true);
            ui.set_loading(false);
        }
    });
    ui.run()?;
    Ok(())
}
