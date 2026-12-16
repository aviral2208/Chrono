//! `screentime-cli track` subcommand: continuous sampling and SQLite persistence.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::{Local, Utc};
use screentime_collector::{
    install_ctrlc_channel, BucketSink, Collector, CollectorConfig, CollectorError, SystemClock,
};
use screentime_core::{MinuteBucket, Period, WeekStart};
use screentime_storage::Storage;
use tracing::{info, warn};

#[cfg(windows)]
use screentime_probe::{WindowsResourceProbe, WindowsWindowProbe};

struct StorageSink {
    storage: Storage,
    last_rollup_at: Instant,
    oldest_unrolled_minute_ts: Option<i64>,
}

impl StorageSink {
    fn new(storage: Storage) -> Self {
        Self {
            storage,
            last_rollup_at: Instant::now(),
            oldest_unrolled_minute_ts: None,
        }
    }

    fn finalize_rollups(&mut self) -> Result<()> {
        if let Some(min_ts) = self.oldest_unrolled_minute_ts.take() {
            if let Some(dt) = chrono::DateTime::<Utc>::from_timestamp(min_ts, 0) {
                let (hour_start, _) = Period::Hour.bounds_in_tz(&Local, dt, WeekStart::Monday)?;
                self.storage
                    .rollup_minutes_to_hours_since(&Local, hour_start.timestamp())?;
                self.storage.rollup_hours_to_days(&Local)?;
            }
        }
        Ok(())
    }
}

impl BucketSink for StorageSink {
    fn write_minute_buckets(&mut self, buckets: &[MinuteBucket]) -> Result<(), CollectorError> {
        self.storage
            .write_minute_buckets(buckets)
            .map_err(|err| CollectorError::Sink(err.to_string()))?;

        if let Some(min_ts) = buckets.iter().map(|b| b.minute_ts).min() {
            self.oldest_unrolled_minute_ts = Some(
                self.oldest_unrolled_minute_ts
                    .map_or(min_ts, |prev| prev.min(min_ts)),
            );
        }

        // Efficiency: roll up incremental hours at most once every 15 minutes during tracking.
        if self.last_rollup_at.elapsed() >= Duration::from_secs(15 * 60) {
            if let Err(err) = self.finalize_rollups() {
                warn!(%err, "periodic rollup failed; will retry later");
            }
            self.last_rollup_at = Instant::now();
        }

        Ok(())
    }
}

/// Runs the continuous background collector and writes 1-minute buckets to SQLite until Ctrl+C.
pub fn run_track(db_path: &Path, track_background: bool, retention_days: i64) -> Result<()> {
    #[cfg(not(windows))]
    {
        let _ = (db_path, track_background, retention_days);
        anyhow::bail!("`screentime-cli track` currently supports Windows only");
    }

    #[cfg(windows)]
    {
        let mut storage = Storage::open(db_path)?;
        let pruned = storage.prune_old_minutes(&Local, Utc::now(), retention_days.max(1))?;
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
            StorageSink::new(storage),
            config,
        );
        collector.run(&stop_rx)?;

        info!("tracker stopped and flushed cleanly");
        Ok(())
    }
}
