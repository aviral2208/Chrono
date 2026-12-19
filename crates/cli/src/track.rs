//! Command-line tracking.
use anyhow::Result;
use chrono::{Local, Utc};
use screentime_collector::{
    install_ctrlc_channel, sink::StorageSink, Collector, CollectorConfig, SystemClock,
};
#[cfg(windows)]
use screentime_probe::{WindowsResourceProbe, WindowsWindowProbe};
use screentime_storage::Storage;
use std::path::Path;
use tracing::info;

pub(crate) use screentime_storage::lock_tracker;

/// Runs the continuous background collector and writes 1-minute buckets to SQLite until Ctrl+C.
pub fn run_track(db_path: &Path, track_background: bool, retention_days: i64) -> Result<()> {
    #[cfg(not(windows))]
    {
        let _ = (db_path, track_background, retention_days);
        anyhow::bail!("`screentime-cli track` currently supports Windows only");
    }

    #[cfg(windows)]
    {
        let _tracker_lock = lock_tracker(db_path)?;
        let mut storage = Storage::open(db_path)?;
        let pruned = storage.prune_old_minutes(&Local, Utc::now(), retention_days)?;
        info!(
            db = %db_path.display(),
            pruned,
            track_background,
            "starting screentime tracker (press Ctrl+C to stop and flush)"
        );

        let win_probe = WindowsWindowProbe::new();
        let res_probe = WindowsResourceProbe::new()?;
        let stop_rx = install_ctrlc_channel()?;

        let config = CollectorConfig {
            track_background,
            ..CollectorConfig::default()
        };

        let mut collector = Collector::new(
            win_probe,
            res_probe,
            SystemClock::new(),
            StorageSink::new(storage).after_startup(retention_days, Utc::now()),
            config,
        );
        collector.run(&stop_rx)?;

        info!("tracker stopped and flushed cleanly");
        Ok(())
    }
}
