//! Poll a read-only connection off the UI thread. No tracker ownership or migrations.
use crate::{
    generated::{OverviewWindow, Summary, WidgetWindow},
    overview::{self, Request},
    Job,
};
use chrono::{DateTime, Local, Timelike, Utc};
use screentime_storage::Reader;
use slint::{winit_030::WinitWindowAccessor, ComponentHandle, Timer, TimerMode};
use std::{
    cell::Cell,
    path::Path,
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(clap::Parser)]
pub struct Options {
    /// Override the shared tracker database.
    #[arg(long)]
    pub db: Option<std::path::PathBuf>,
    /// Use the fixed review clock for a seeded file.
    #[arg(long, requires = "db")]
    pub demo: bool,
    #[arg(long)]
    pub light: bool,
    #[arg(long)]
    pub widget: bool,
    #[arg(long, requires = "widget")]
    pub on_top: bool,
}

#[derive(Clone, Copy)]
pub struct Clock(Option<DateTime<Utc>>);
impl Clock {
    pub fn new(demo: bool) -> anyhow::Result<Self> {
        Ok(Self(if demo {
            Some("2026-12-19T17:35:00+05:30".parse()?)
        } else {
            None
        }))
    }
    pub fn now(self) -> DateTime<Utc> {
        self.0.unwrap_or_else(Utc::now)
    }
    pub fn demo(self) -> bool {
        self.0.is_some()
    }
}

#[derive(Default)]
pub struct Source {
    pub reader: Option<Reader>,
    stamp: Option<Stamp>,
    latest: Option<i64>,
}

#[derive(PartialEq)]
struct Stamp {
    version: i64,
    date: chrono::NaiveDate,
    hour: u32,
    offset: i32,
    dashboard: bool,
}
impl Source {
    pub fn invalidate(&mut self) {
        self.stamp = None;
    }
    pub fn check(
        &mut self,
        path: &Path,
        now: DateTime<Utc>,
        dashboard: bool,
    ) -> anyhow::Result<bool> {
        if !path.try_exists()? {
            anyhow::bail!("Waiting for the tracker database")
        }
        if self.reader.is_none() {
            self.reader = Some(Reader::open(path)?);
        }
        let version = self
            .reader
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Missing reader"))?
            .data_version()?;
        let local = now.with_timezone(&Local);
        let stamp = Stamp {
            version,
            date: local.date_naive(),
            hour: local.hour(),
            offset: local.offset().local_minus_utc(),
            dashboard,
        };
        if self.stamp.as_ref() == Some(&stamp) {
            return Ok(false);
        }
        if dashboard {
            self.latest = self
                .reader
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("Missing reader"))?
                .latest_minute()?;
        }
        self.stamp = Some(stamp);
        Ok(true)
    }
    pub fn freshness(&self, now: DateTime<Utc>) -> String {
        let Some(timestamp) = self.latest else {
            return "No recent minutes".into();
        };
        match (now.timestamp().saturating_sub(timestamp)).div_euclid(60) {
            n if n < 0 => "Check system clock".into(),
            0 => "Latest minute · now".into(),
            n @ 1..60 => format!("Latest minute · {n}m ago"),
            n @ 60..1440 => format!("Latest minute · {}h ago", n / 60),
            n => format!("Latest minute · {}d ago", n / 1440),
        }
    }

    pub fn daily(&mut self, path: &Path, mut q: Request) -> Option<Summary> {
        let result = (|| -> anyhow::Result<_> {
            if !self.check(path, q.today, false)? {
                return Ok(None);
            }
            q.period = 1;
            q.at = q.today;
            let db = self
                .reader
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("Missing reader"))?;
            Ok(Some(
                overview::load(db, q, &mut Default::default())?.summary,
            ))
        })();
        result.unwrap_or_else(|_| {
            *self = Self::default();
            Some(Summary {
                previous: "Database unavailable".into(),
                ..Default::default()
            })
        })
    }
}

pub fn schedule(
    ui: &OverviewWindow,
    send: mpsc::Sender<Job>,
    selection: Rc<Cell<Request>>,
    clock: Clock,
) -> Timer {
    let weak = ui.as_weak();
    let tx = send.clone();
    ui.on_refresh_data(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut q = selection.get();
        let now = clock.now();
        let days = now
            .with_timezone(&Local)
            .date_naive()
            .signed_duration_since(q.today.with_timezone(&Local).date_naive())
            .num_days();
        q.advance(now);
        selection.set(q);
        ui.set_revision(q.revision as i32);
        ui.set_today_label(
            now.with_timezone(&Local)
                .format("%A, %-d %B")
                .to_string()
                .into(),
        );
        let _ = tx.send(Job::Home(crate::home::Edit::Load));
        let _ = tx.send(Job::Overview(q, true));
        ui.invoke_refresh_calendar(days.clamp(-365, 365) as i32);
    });
    let weak = ui.as_weak();
    let timer = Timer::default();
    let previous = Cell::new(None);
    let last = Cell::new(Instant::now());
    let poll = move || {
        let Some(ui) = weak.upgrade() else { return };
        let visible = ui.window().is_visible()
            && !ui
                .window()
                .with_winit_window(|w| w.is_minimized())
                .flatten()
                .unwrap_or(false);
        let mode = if visible {
            Some(true)
        } else if ui.get_prefs().enabled {
            Some(false)
        } else {
            None
        };
        let changed = previous.get() != mode;
        if mode.is_none() {
            previous.set(None);
        }
        let Some(full) = mode else { return };
        if ui.get_checking()
            || (!changed && last.get().elapsed() < Duration::from_secs(if full { 5 } else { 30 }))
        {
            return;
        }
        previous.set(mode);
        last.set(Instant::now());
        if full {
            ui.invoke_command(0, false);
        }
        ui.set_checking(true);
        let _ = send.send(Job::Poll(full));
    };
    ui.on_poll(poll);
    let weak = ui.as_weak();
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        if let Some(ui) = weak.upgrade() {
            ui.invoke_poll();
        }
    });
    timer
}

pub fn standalone(
    view: &WidgetWindow,
    path: &Path,
    clock: Clock,
    initial: Request,
) -> anyhow::Result<Timer> {
    let (send, rx) = mpsc::sync_channel(1);
    let weak = view.as_weak();
    let path = path.to_owned();
    std::thread::Builder::new()
        .name("widget-reader".into())
        .spawn(move || {
            let mut source = Source::default();
            while rx.recv().is_ok() {
                let q = Request {
                    today: clock.now(),
                    ..initial
                };
                if let Some(stats) = source.daily(&path, q) {
                    if weak
                        .upgrade_in_event_loop(move |view| view.set_stats(stats))
                        .is_err()
                    {
                        break;
                    }
                }
            }
        })?;
    send.send(())?;
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(30), move || {
        let _ = send.try_send(());
    });
    Ok(timer)
}
