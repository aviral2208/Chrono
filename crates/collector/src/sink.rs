//! Storage maintenance shared by CLI and daemon.
use crate::{BucketSink, CollectorError};
use chrono::{Local, Utc};
use screentime_core::MinuteBucket;
use screentime_storage::Storage;
use std::time::{Duration, Instant};
use tracing::warn;
type ActiveTask = Box<dyn FnMut(&mut Storage) + Send>;
/// Shared SQLite writer with independent rollup and retention retries.
pub struct StorageSink {
    retention: i64,
    last_day: Option<chrono::NaiveDate>,
    retry_after: Option<chrono::DateTime<Utc>>,
    storage: Storage,
    report: Option<Box<dyn Fn(bool) + Send>>,
    failed: bool,
    active_task: Option<ActiveTask>,
    last_rollup_at: Instant,
}

impl StorageSink {
    /// Default retention, due on the first maintenance tick.
    pub fn new(storage: Storage) -> Self {
        Self {
            storage,
            report: None,
            failed: false,
            active_task: None,
            retention: 30,
            last_day: None,
            retry_after: None,
            last_rollup_at: Instant::now(),
        }
    }

    /// Set a validated retention period and record successful startup maintenance.
    pub fn after_startup(mut self, days: i64, now: chrono::DateTime<Utc>) -> Self {
        self.retention = days;
        self.last_day = Some(now.with_timezone(&Local).date_naive());
        self
    }
    /// Notify a nonblocking status observer once per transition.
    pub fn with_status(mut self, report: impl Fn(bool) + Send + 'static) -> Self {
        self.report = Some(Box::new(report));
        self
    }
    /// Register nonblocking work on active observations, retaining a single writer.
    pub fn with_active_task(mut self, task: impl FnMut(&mut Storage) + Send + 'static) -> Self {
        self.active_task = Some(Box::new(task));
        self
    }
    fn finalize_rollups(&mut self) -> Result<(), screentime_storage::StorageError> {
        if self.storage.local_rollups_allowed()? {
            self.storage.refresh_dirty(&Local)?;
        }
        Ok(())
    }
}

impl BucketSink for StorageSink {
    fn active(&mut self, _now: chrono::DateTime<Utc>) {
        if let Some(task) = &mut self.active_task {
            task(&mut self.storage)
        }
    }
    fn maintain(&mut self, now: chrono::DateTime<Utc>) {
        let day = now.with_timezone(&Local).date_naive();
        if self.last_day.is_some_and(|d| day <= d) || self.retry_after.is_some_and(|t| now < t) {
            return;
        }
        match self.storage.prune_local(now, self.retention) {
            Ok(_) => {
                self.last_day = Some(day);
                self.retry_after = None;
            }
            Err(_) => {
                warn!("daily maintenance failed");
                self.retry_after = now.checked_add_signed(chrono::TimeDelta::minutes(1));
            }
        }
    }
    fn finish(&mut self) -> Result<(), CollectorError> {
        self.finalize_rollups()
            .map_err(|e| CollectorError::Sink(e.to_string()))
    }
    fn write_minute_buckets(&mut self, buckets: &[MinuteBucket]) -> Result<(), CollectorError> {
        let result = self.storage.write_minute_buckets(buckets);
        if result.is_err() != self.failed {
            self.failed = result.is_err();
            if let Some(report) = &self.report {
                report(self.failed)
            }
        }
        result.map_err(|err| CollectorError::Sink(err.to_string()))?;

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

#[cfg(test)]
mod tests {
    use super::*;
    use screentime_core::AppId;
    use screentime_storage::QueryGranularity;
    use std::path::Path;

    fn retry_after_failure(table: &str) {
        let uri = format!("file:{table}?mode=memory&cache=shared");
        let mut sink = StorageSink::new(Storage::open(Path::new(&uri)).unwrap());
        let faults = rusqlite::Connection::open(&uri).unwrap();
        faults
            .execute_batch(&format!(
                "CREATE TRIGGER fail BEFORE INSERT ON {table}
          BEGIN SELECT RAISE(ABORT, 'rollup unavailable'); END;"
            ))
            .unwrap();
        let first = MinuteBucket {
            app_id: AppId::from_raw_path("editor.exe"),
            exe_path: "editor.exe".into(),
            minute_ts: 1_800_000_000,
            focused_s: 17,
            visible_s: 0,
            hidden_s: 0,
            background_s: 0,
            cpu_sum: 0.0,
            cpu_n: 0,
            gpu_sum: 0.0,
            gpu_n: 0,
            mem_sum: 0,
            mem_n: 0,
            energy_est_mwh: 0.0,
        };
        let due = Duration::from_secs(901);
        sink.last_rollup_at = Instant::now() - due;
        sink.write_minute_buckets(std::slice::from_ref(&first))
            .unwrap();
        let days = |sink: &StorageSink| {
            sink.storage
                .query_range(QueryGranularity::Day, 0, 2_000_000_000, None)
                .unwrap()
        };
        assert!(days(&sink).is_empty());
        faults.execute_batch("DROP TRIGGER fail").unwrap();
        sink.last_rollup_at = Instant::now() - due;
        if table == "usage_hour" {
            let next = MinuteBucket {
                minute_ts: first.minute_ts + 7200,
                focused_s: 5,
                ..first
            };
            sink.write_minute_buckets(&[next]).unwrap();
            assert_eq!(days(&sink).iter().map(|r| r.focused_s).sum::<u64>(), 22);
        } else {
            // A retry with no new dirty minute must still finish the day stage.
            sink.write_minute_buckets(&[]).unwrap();
            assert_eq!(days(&sink).first().map(|r| r.focused_s), Some(17));
        }
    }

    #[test]
    fn retry_hour_after_crossing_into_later_hour() {
        retry_after_failure("usage_hour");
    }
    #[test]
    fn retry_day_after_successful_hour() {
        retry_after_failure("usage_day");
    }

    #[test]
    fn unchanged_history_is_not_rewritten() {
        let uri = "file:dirty?mode=memory&cache=shared";
        let mut sink = StorageSink::new(Storage::open(Path::new(uri)).unwrap());
        let db = rusqlite::Connection::open(uri).unwrap();
        let row = MinuteBucket {
            app_id: AppId::from_raw_path("demo"),
            exe_path: "demo".into(),
            minute_ts: 1800000000,
            focused_s: 10,
            visible_s: 0,
            hidden_s: 0,
            background_s: 0,
            cpu_sum: 1.,
            cpu_n: 1,
            gpu_sum: 0.,
            gpu_n: 0,
            mem_sum: 1,
            mem_n: 1,
            energy_est_mwh: 0.,
        };
        sink.write_minute_buckets(std::slice::from_ref(&row))
            .unwrap();
        sink.finalize_rollups().unwrap();
        db.execute_batch("CREATE TRIGGER protect BEFORE UPDATE ON usage_day BEGIN SELECT RAISE(ABORT,'rewrote clean day'); END;").unwrap();
        sink.write_minute_buckets(&[MinuteBucket {
            minute_ts: row.minute_ts + 86400,
            ..row
        }])
        .unwrap();
        sink.finalize_rollups().unwrap();
        assert_eq!(
            sink.storage
                .query_range(QueryGranularity::Day, 0, 2000000000, None)
                .unwrap()[0]
                .focused_s,
            20
        );
    }

    #[test]
    fn daily_maintenance_retries_after_rollback_without_new_samples() {
        let uri = "file:uptime?mode=memory&cache=shared";
        let mut sink = StorageSink::new(Storage::open(Path::new(uri)).unwrap());
        let db = rusqlite::Connection::open(uri).unwrap();
        db.execute_batch(
            "INSERT INTO apps(exe_path,display_name) VALUES ('old','old');
 INSERT INTO usage_minute VALUES (1,0,30,0,0,0,0,0,0,0,0,0,0);
 INSERT INTO pending_rollup VALUES(0);
 CREATE TRIGGER fault BEFORE INSERT ON usage_day BEGIN SELECT RAISE(ABORT,'fault'); END;",
        )
        .unwrap();
        let later = chrono::DateTime::from_timestamp(86400 * 40, 0).unwrap();
        sink.maintain(later);
        assert_eq!(
            sink.storage
                .query_range(QueryGranularity::Minute, 0, 60, None)
                .unwrap()
                .len(),
            1
        );
        db.execute_batch("DROP TRIGGER fault").unwrap();
        sink.maintain(later + chrono::TimeDelta::minutes(2));
        assert!(sink
            .storage
            .query_range(QueryGranularity::Minute, 0, 60, None)
            .unwrap()
            .is_empty());
        assert_eq!(
            sink.storage
                .query_range(QueryGranularity::Day, -86400, 86400, None)
                .unwrap()[0]
                .focused_s,
            30
        );
    }
}
