//! Per-user Windows tracking application.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod logs;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod runtime {
    use anyhow::{Context, Result};
    use chrono::Utc;
    use clap::Parser;
    use screentime_collector::{
        runner::Control, sink::StorageSink, Collector, CollectorConfig, SystemClock,
    };
    use screentime_probe::{WindowsResourceProbe, WindowsWindowProbe};
    use screentime_storage::{default_db_path, lock_tracker, retention_cutoff, Storage};
    use std::{path::PathBuf, sync::mpsc, time::Duration};

    #[derive(Parser, Debug)]
    struct Options {
        /// Include debug messages without executable or window details.
        #[arg(long)]
        debug: bool,
        /// Override the shared tracker path.
        #[arg(long,default_value_os_t=default_db_path())]
        db: PathBuf,
        /// Include processes without tracked windows.
        #[arg(long)]
        track_background: bool,
        /// Restore manual pause across an explicit restart.
        #[arg(long)]
        paused: bool,
        /// The dashboard reports launch failures.
        #[arg(long, hide = true)]
        managed: bool,
        /// Stop sampling after this many minutes of inactivity.
        #[arg(long,default_value_t=5,value_parser=clap::value_parser!(u64).range(1..=120))]
        idle_minutes: u64,
        /// Days of raw history to retain.
        #[arg(long, default_value_t = 30)]
        retention_days: i64,
        /// Omit the notification icon for diagnostics.
        #[arg(long)]
        no_tray: bool,
        /// Stop after this many seconds (up to 72 hours plus a shutdown margin).
        #[arg(long,value_parser=clap::value_parser!(u64).range(1..=259260))]
        run_for: Option<u64>,
    }

    fn collect(
        o: Options,
        health: impl Fn(bool) + Send + 'static,
        rx: mpsc::Receiver<Control>,
    ) -> Result<()> {
        let mut db = Storage::open(&o.db)?;
        let now = Utc::now();
        db.prune_local(now, o.retention_days)?;
        let sink = StorageSink::new(db)
            .after_startup(o.retention_days, now)
            .with_status(health)
            .with_active_task(super::icons::maintenance());
        let mut collector = Collector::new(
            WindowsWindowProbe::new(),
            WindowsResourceProbe::new()?,
            SystemClock::new(),
            sink,
            CollectorConfig {
                track_background: o.track_background,
                idle_threshold: Duration::from_secs(o.idle_minutes * 60),
                ..Default::default()
            },
        );
        collector.run_controlled(|wait| match rx.recv_timeout(wait) {
            Ok(cmd) => cmd,
            Err(mpsc::RecvTimeoutError::Timeout) => Control::Tick,
            Err(mpsc::RecvTimeoutError::Disconnected) => Control::Stop,
        })?;
        Ok(())
    }

    pub(super) fn run() -> Result<()> {
        let o = Options::parse();
        retention_cutoff(Utc::now(), o.retention_days)?;
        let _guard = lock_tracker(&o.db)?;
        super::logs::install(&o.db.canonicalize()?, o.debug)?;
        tracing::info!("daemon started");
        let (tx, rx) = mpsc::channel();
        let mut desktop = super::desktop::Desktop::open(
            &tx,
            o.no_tray,
            o.db.canonicalize()?,
            o.retention_days,
            o.track_background,
            o.paused,
            o.idle_minutes,
        )?;
        let completion = desktop.completion();
        let health = desktop.health();
        if let Some(seconds) = o.run_for {
            let timer = tx.clone();
            std::thread::Builder::new()
                .name("deadline".into())
                .spawn(move || {
                    std::thread::sleep(Duration::from_secs(seconds));
                    let _ = timer.send(Control::Stop);
                })?;
        }
        let worker = std::thread::Builder::new()
            .name("collector".into())
            .spawn(move || {
                let _completion = completion;
                collect(o, health, rx)
            })?;
        let events = desktop.pump(&tx);
        let _ = tx.send(Control::Stop);
        let result = worker.join().ok().context("collector thread panicked")?;
        events?;
        result?;
        tracing::info!("daemon stopped");
        Ok(())
    }
}
#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    let result = runtime::run();
    if let Err(err) = &result {
        tracing::error!("daemon failed");
        if !std::env::args_os().any(|arg| arg == "--no-tray" || arg == "--managed") {
            use windows::{
                core::{w, HSTRING},
                Win32::UI::WindowsAndMessaging::*,
            };
            let message = HSTRING::from(err.to_string());
            // SAFETY: Both UTF-16 strings live throughout the modal call.
            unsafe {
                MessageBoxW(None, &message, w!("Chrono"), MB_OK | MB_ICONERROR);
            }
        }
    }
    result
}
#[cfg(not(windows))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("Windows only")
}
#[cfg(windows)]
mod icons;
