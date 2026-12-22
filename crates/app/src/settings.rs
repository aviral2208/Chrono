//! Per-database preferences, daemon status and managed widget.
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
    #[serde(default)]
    track_on_open: Option<bool>,
    #[serde(default = "default_retention")]
    retention: i32,
    #[serde(default = "default_idle")]
    idle: i32,
    #[serde(default)]
    system_theme: bool,
    #[serde(default = "default_page")]
    launch_page: i32,
    #[serde(default)]
    close_mode: i32,
    #[serde(default)]
    locked: bool,
    #[serde(default)]
    bounds: Option<crate::window::Bounds>,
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
fn default_idle() -> i32 {
    5
}
fn default_page() -> i32 {
    3
}
fn default_retention() -> i32 {
    30
}
impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            track_on_open: None,
            retention: default_retention(),
            dark: true,
            idle: 5,
            system_theme: false,
            launch_page: 3,
            close_mode: 0,
            locked: false,
            bounds: None,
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
            config.version == 1
                && config.retention > 0
                && (1..=120).contains(&config.idle)
                && (0..=3).contains(&config.launch_page)
                && (0..=2).contains(&config.close_mode)
                && (0..=2).contains(&config.metric),
            "Unsupported settings"
        );
        Ok(config)
    }
    fn prefs(&self) -> Preferences {
        Preferences {
            enabled: self.enabled,
            locked: self.locked,
            top: self.top,
            px: self.x,
            py: self.y,
            metric: self.metric,
            chart: self.chart,
            comparison: self.comparison,
        }
    }
    fn save(
        ui: &OverviewWindow,
        file: &Path,
        bounds: Option<crate::window::Bounds>,
    ) -> anyhow::Result<()> {
        let p = ui.get_prefs();
        let config = Self {
            version: 1,
            track_on_open: match ui.get_tracking_choice() {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            },
            retention: ui.get_retention(),
            dark: ui.get_dark(),
            system_theme: ui.get_system_theme(),
            idle: ui.get_idle_minutes(),
            launch_page: ui.get_launch_page(),
            close_mode: ui.get_close_mode(),
            locked: p.locked,
            bounds,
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
            if !view.get_prefs().locked {
                let _ = view.window().with_winit_window(|w| w.drag_window());
            }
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
        if flags == 0 && ui.get_connected() && !ui.get_managing() {
            ui.set_tracker_error("Tracker stopped. Start it again to resume.".into());
            ui.invoke_warn("Tracker stopped. Open Settings to restart.".into());
        }
        if flags != 0 {
            ui.set_tracker_error("".into());
            if let Some((days, idle)) = daemon::key(&path).ok().and_then(|key| daemon::policy(&key))
            {
                if !ui.get_managing()
                    && (days != ui.get_retention() || idle != ui.get_idle_minutes())
                {
                    ui.set_idle_minutes(idle);
                    ui.set_retention(days);
                    ui.invoke_configure();
                }
            }
        }
        if ui.get_view() == 4 {
            let state = if flags != 0 && !ui.get_bounded() {
                crate::lifecycle::executable()
                    .ok()
                    .and_then(|exe| daemon::sign_in(&path, &exe, None).ok())
            } else {
                None
            };
            ui.set_can_register(state.is_some());
            ui.set_sign_in(state.unwrap_or(false));
        }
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

pub fn install(
    ui: &OverviewWindow,
    db: &Path,
    light: bool,
    widget_only: bool,
    top: bool,
) -> anyhow::Result<()> {
    let file = file(db);
    let cfg = Config::read(&file);
    let writable = cfg.is_ok();
    let cfg = cfg.unwrap_or_default();
    if !writable {
        ui.invoke_warn("Invalid settings file. Changes will be temporary.".into());
    }
    ui.set_tracking_choice(cfg.track_on_open.map_or(-1, i32::from));
    ui.set_retention(cfg.retention);
    ui.set_idle_minutes(cfg.idle);
    ui.set_launch_page(cfg.launch_page);
    ui.set_close_mode(cfg.close_mode);
    ui.set_system_theme(cfg.system_theme && !light);
    ui.set_data_path(db.to_string_lossy().as_ref().into());
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    let bounds = crate::window::install(ui, cfg.bounds);
    let weak = ui.as_weak();
    ui.on_policy(move |idle, days| {
        let Some(ui) = weak.upgrade() else { return };
        if ui.get_demo() || ui.get_managing() || !(1..=120).contains(&idle) || days < 1 {
            return;
        }
        ui.invoke_command(0, false);
        ui.set_idle_minutes(idle);
        ui.set_retention(days);
        ui.invoke_configure();
        if ui.get_connected() {
            ui.invoke_manage("apply".into());
        } else {
            ui.invoke_warn("Saved for the next tracker launch.".into());
        }
    });
    let mut prefs = cfg.prefs();
    prefs.enabled |= widget_only;
    prefs.top |= top;
    ui.set_prefs(prefs);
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
            crate::lifecycle::show(&ui);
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
                    if ui.get_system_theme() && !ui.window().is_visible() {
                        if let Some(theme) =
                            view.window().with_winit_window(|w| w.theme()).flatten()
                        {
                            ui.set_dark(theme == slint::winit_030::winit::window::Theme::Dark);
                        }
                    }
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
            if !writable || Config::save(&ui, &file, bounds.get()).is_err() {
                ui.invoke_warn("Could not save settings.".into());
            }
        }
    });
    ui.invoke_refresh_widget();
    Ok(())
}
