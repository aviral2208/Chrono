//! Preferences for the explicit preview database and live, session-only daemon commands.
use crate::{
    desktop,
    generated::{OverviewWindow, Preferences, WidgetWindow},
};
use screentime_daemon as daemon;
use serde::{Deserialize, Serialize};
use slint::{winit_030::WinitWindowAccessor, ComponentHandle, Timer, TimerMode};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    version: u8,
    dark: bool,
    reduced: bool,
    enabled: bool,
    top: bool,
    x: i32,
    y: i32,
    metric: i32,
    chart: bool,
    comparison: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            dark: true,
            reduced: false,
            enabled: false,
            top: false,
            x: 48,
            y: 64,
            metric: 0,
            chart: true,
            comparison: true,
        }
    }
}
impl Config {
    fn read(file: &Path) -> anyhow::Result<Self> {
        let data = match fs::read_to_string(file) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let config: Self = toml::from_str(&data)?;
        anyhow::ensure!(
            config.version == 1 && (0..=2).contains(&config.metric),
            "Unsupported settings"
        );
        Ok(config)
    }
    fn prefs(&self) -> Preferences {
        Preferences {
            enabled: self.enabled,
            top: self.top,
            px: self.x,
            py: self.y,
            metric: self.metric,
            chart: self.chart,
            comparison: self.comparison,
        }
    }
    fn save(ui: &OverviewWindow, file: &Path) -> anyhow::Result<()> {
        let p = ui.get_prefs();
        let config = Self {
            version: 1,
            dark: ui.get_dark(),
            reduced: ui.get_reduced(),
            enabled: p.enabled,
            top: p.top,
            x: p.px,
            y: p.py,
            metric: p.metric,
            chart: p.chart,
            comparison: p.comparison,
        };
        let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
        use std::io::Write;
        let data = toml::to_string_pretty(&config)?;
        let mut out = fs::File::create_new(&tmp)?;
        let result = out.write_all(data.as_bytes()).and_then(|_| {
            drop(out);
            fs::rename(&tmp, file)
        });
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result?;
        Ok(())
    }
}

fn setup(view: &WidgetWindow) {
    let weak = view.as_weak();
    view.on_drag(move || {
        if let Some(view) = weak.upgrade() {
            let _ = view.window().with_winit_window(|w| w.drag_window());
        }
    });
    let weak = view.as_weak();
    view.window().on_close_requested(move || {
        if let Some(view) = weak.upgrade() {
            view.invoke_dismiss();
        }
        slint::CloseRequestResponse::HideWindow
    });
}

fn tracker(ui: &OverviewWindow, path: &Path) {
    let path = path.to_owned();
    let weak = ui.as_weak();
    ui.on_command(move |field, on| {
        let Some(ui) = weak.upgrade() else { return };
        let change = (field != 0).then_some((field as usize, on));
        let flags = daemon::key(&path)
            .ok()
            .filter(|_| !ui.get_demo())
            .as_ref()
            .and_then(|k| daemon::contact(k, change).ok())
            .unwrap_or(0);
        ui.set_connected(flags != 0);
        ui.set_paused(flags & daemon::PAUSED != 0);
        ui.set_background_on(flags & daemon::BACKGROUND != 0);
        ui.set_tracking_status(
            if flags == 0 {
                "No daemon connected to this database"
            } else if flags & daemon::RETRY != 0 {
                "Storage error"
            } else if ui.get_paused() {
                "Paused"
            } else if flags & daemon::SUSPENDED != 0 {
                "Suspended"
            } else {
                "Tracking"
            }
            .into(),
        );
        if field != 0 && flags != 0 {
            let weak = ui.as_weak();
            Timer::single_shot(Duration::from_millis(200), move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_command(0, false);
                }
            });
        }
        if field != 0 && flags == 0 {
            ui.invoke_warn("Daemon unavailable".into());
        }
    });
}

fn file(db: &Path) -> PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(".settings.toml");
    name.into()
}

pub fn standalone(
    path: &Path,
    initial: crate::overview::Request,
    clock: crate::live::Clock,
    light: bool,
    top: bool,
) -> anyhow::Result<()> {
    let cfg = Config::read(&file(path))?;
    let view = WidgetWindow::new()?;
    setup(&view);
    let mut p = cfg.prefs();
    p.top |= top;
    view.set_prefs(p);
    let _reader = crate::live::standalone(&view, path, clock, initial)?;
    view.set_dark(cfg.dark && !light);
    let weak = view.as_weak();
    view.on_dismiss(move || {
        if let Some(view) = weak.upgrade() {
            let _ = view.hide();
        }
    });
    view.on_open_dashboard({
        let path = path.to_owned();
        move || {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe)
                    .arg("--db")
                    .arg(&path)
                    .args(clock.demo().then_some("--demo"))
                    .spawn();
            }
        }
    });
    view.show()?;
    desktop::refresh(&view, true);
    let timer = Timer::default();
    let weak = view.as_weak();
    {
        timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            if let Some(view) = weak.upgrade() {
                desktop::refresh(&view, false);
            }
        });
    }
    slint::run_event_loop()?;
    Ok(())
}

pub fn install(ui: &OverviewWindow, db: &Path, light: bool) -> anyhow::Result<()> {
    let file = file(db);
    let cfg = Config::read(&file);
    let writable = cfg.is_ok();
    let cfg = cfg.unwrap_or_default();
    if !writable {
        ui.invoke_warn("Invalid settings file. Changes will be temporary.".into());
    }
    ui.set_prefs(cfg.prefs());
    ui.set_dark(cfg.dark && !light);
    ui.set_reduced(cfg.reduced);
    tracker(ui, db);
    let widget = WidgetWindow::new()?;
    setup(&widget);
    let weak = ui.as_weak();
    widget.on_dismiss(move || {
        if let Some(ui) = weak.upgrade() {
            let mut p = ui.get_prefs();
            p.enabled = false;
            ui.set_prefs(p);
        }
    });
    let weak = ui.as_weak();
    widget.on_open_dashboard(move || {
        if let Some(ui) = weak.upgrade() {
            let _ = ui.show();
            let _ = ui.window().with_winit_window(|w| {
                w.set_minimized(false);
                w.focus_window();
            });
        }
    });
    let weak = ui.as_weak();
    ui.on_place(move |x, y| {
        if let Some(ui) = weak.upgrade() {
            if let (Ok(px), Ok(py)) = (x.trim().parse(), y.trim().parse()) {
                let mut p = ui.get_prefs();
                p.px = px;
                p.py = py;
                ui.set_prefs(p);
            } else {
                ui.invoke_warn("Use whole numbers for X and Y.".into());
            }
        }
    });
    let weak = ui.as_weak();
    let timer = Timer::default();
    ui.on_refresh_widget(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let p = ui.get_prefs();
        widget.set_stats(ui.get_today_stats());
        widget.set_prefs(p.clone());
        widget.set_dark(ui.get_dark());
        if p.enabled {
            if !widget.window().is_visible() && widget.show().is_err() {
                ui.invoke_warn("Could not show widget".into());
                return;
            }
            desktop::refresh(&widget, true);
            let view = widget.as_weak();
            let owner = ui.as_weak();
            timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
                if let (Some(view), Some(ui)) = (view.upgrade(), owner.upgrade()) {
                    let mut p = ui.get_prefs();
                    let pos = view.window().position();
                    if pos.x > -30000 && (pos.x, pos.y) != (p.px, p.py) {
                        p.px = pos.x;
                        p.py = pos.y;
                        ui.set_prefs(p);
                        return;
                    }
                    desktop::refresh(&view, false);
                }
            });
        } else {
            timer.stop();
            let _ = widget.hide();
        }
    });
    let weak = ui.as_weak();
    ui.on_configure(move || {
        if let Some(ui) = weak.upgrade() {
            ui.invoke_refresh_widget();
            if !writable || Config::save(&ui, &file).is_err() {
                ui.invoke_warn("Could not save settings.".into());
            }
        }
    });
    ui.invoke_refresh_widget();
    Ok(())
}
