//! Keep process creation and waiting off the dashboard event thread.
use crate::{generated::OverviewWindow, Job};
use screentime_daemon::{
    self as daemon,
    instance::{Instance, Request},
};
use slint::{winit_030::WinitWindowAccessor, ComponentHandle, Timer, TimerMode};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

pub fn executable() -> std::io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("screentime-daemon.exe"))
}

fn launch(
    path: &Path,
    run_for: Option<u64>,
    days: i64,
    idle: i32,
    flags: usize,
) -> anyhow::Result<()> {
    if daemon::key(path)
        .ok()
        .is_some_and(|k| daemon::contact(&k, None).unwrap_or(0) != 0)
    {
        return Ok(());
    }
    let mut command = Command::new(executable()?);
    command
        .arg("--managed")
        .arg("--db")
        .arg(path)
        .arg("--idle-minutes")
        .arg(idle.to_string())
        .arg("--retention-days")
        .arg(days.to_string());
    if flags & daemon::BACKGROUND != 0 {
        command.arg("--track-background");
    }
    if flags & daemon::PAUSED != 0 {
        command.arg("--paused");
    }
    if let Some(seconds) = run_for {
        command.arg("--run-for").arg(seconds.to_string());
    }
    let mut child = command.spawn()?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(12) {
        if child.try_wait()?.is_some() {
            anyhow::bail!("Tracker exited during launch");
        }
        if daemon::key(path)
            .ok()
            .is_some_and(|k| daemon::contact(&k, None).unwrap_or(0) != 0)
        {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!("Startup timed out")
}

pub fn show(ui: &OverviewWindow) {
    let _ = ui.show();
    ui.invoke_restore_window();
    let _ = ui.window().with_winit_window(|w| {
        w.set_minimized(false);
        w.focus_window();
    });
    ui.invoke_poll();
}

fn manage(ui: &OverviewWindow, db: &Path, run_for: Option<u64>) {
    let weak = ui.as_weak();
    let path = db.to_owned();
    ui.on_manage(move |action| {
        let Some(ui) = weak.upgrade() else { return };
        if ui.get_managing() {
            return;
        }
        if action == "quit" {
            ui.invoke_save_bounds();
        }
        // The daemon may have exited since the last periodic status check.
        if action != "decline" && action != "apply" {
            ui.invoke_command(0, false);
        }
        if action == "quit" && !ui.get_connected() {
            let _ = slint::quit_event_loop();
            return;
        }
        if ui.get_demo() {
            return;
        }
        match action.as_str() {
            "decline" | "stop" => {
                ui.set_tracking_choice(0);
                ui.invoke_configure();
                if action == "decline" || !ui.get_connected() {
                    return;
                }
            }
            "start" => {
                ui.set_tracking_choice(1);
                ui.invoke_configure();
            }
            "startup" => {
                if run_for.is_none() {
                    let desired = !ui.get_sign_in();
                    let result = executable()
                        .map_err(anyhow::Error::from)
                        .and_then(|exe| daemon::sign_in(&path, &exe, Some(desired)));
                    if result.is_err() {
                        ui.invoke_warn("Could not change sign-in. Check the tray menu.".into());
                    }
                    ui.invoke_command(0, false);
                }
                return;
            }
            "restart" if !ui.get_connected() => {
                ui.set_tracker_error("Tracker already stopped. Choose Start tracking.".into());
                return;
            }
            "restart" | "apply" | "quit" => {}
            _ => return,
        }
        let path = path.clone();
        let days = ui.get_retention();
        let idle = ui.get_idle_minutes();
        let weak = ui.as_weak();
        ui.set_managing(true);
        ui.set_tracker_error("".into());
        let result = std::thread::Builder::new()
            .name("tracker-lifecycle".into())
            .spawn(move || {
                let result = match action.as_str() {
                    "start" => launch(&path, run_for, i64::from(days), idle, 0),
                    "apply" | "restart" => daemon::stop(&path).and_then(|(_, flags)| {
                        launch(&path, run_for, i64::from(days), idle, flags)
                    }),
                    _ => daemon::stop(&path).map(|_| ()),
                };
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.invoke_command(0, false);
                    ui.set_managing(false);
                    if result.is_err() {
                        let reason = if action == "start" {
                            "Start failed. Check the daemon, writer lock and logs."
                        } else {
                            "Could not confirm a clean shutdown or restart. Check the logs."
                        };
                        ui.set_tracker_error(reason.into());
                        ui.invoke_warn(reason.into());
                    } else if action == "quit" {
                        let _ = slint::quit_event_loop();
                    }
                });
            });
        if result.is_err() {
            ui.set_managing(false);
            ui.invoke_warn("Could not run tracker command.".into());
        }
    });
}

pub fn install(
    ui: &OverviewWindow,
    db: &Path,
    instance: Instance,
    send: Sender<Job>,
    run_for: Option<u64>,
) -> Timer {
    ui.set_bounded(run_for.is_some());
    manage(ui, db, run_for);
    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        if let Some(ui) = weak.upgrade() {
            if ui.get_managing() {
                ui.invoke_warn("Wait for the tracker command to finish.".into());
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            ui.invoke_save_bounds();
            if ui.get_close_mode() == 1 {
                ui.window().set_minimized(true);
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            if ui.get_close_mode() == 2 {
                ui.invoke_manage("quit".into());
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            if ui.get_prefs().enabled {
                ui.set_drawer(false);
                ui.set_catalog(Default::default());
                ui.set_lanes(Default::default());
                ui.set_samples(Default::default());
                ui.set_dates(Default::default());
                ui.set_apps(Default::default());
                ui.set_bars(Default::default());
                ui.set_reports(
                    std::rc::Rc::new(slint::VecModel::from(vec![
                        crate::generated::Report::default(
                        );
                        5
                    ]))
                    .into(),
                );
                ui.set_home_ready(false);
                let _ = send.send(Job::Release);
            }
        }
        slint::CloseRequestResponse::HideWindow
    });
    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(350), move || {
        let Some(ui) = weak.upgrade() else { return };
        match instance.take() {
            Some(Request::Open) => show(&ui),
            Some(Request::Quit) => {
                ui.invoke_save_bounds();
                let _ = slint::quit_event_loop();
            }
            Some(kind) => {
                let mut p = ui.get_prefs();
                p.enabled = true;
                p.top |= kind == Request::Top;
                ui.set_prefs(p);
                ui.invoke_refresh_widget();
            }
            None => {}
        }
    });
    timer
}
