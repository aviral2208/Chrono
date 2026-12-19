use screentime_collector::{BucketSink, CollectorError};
use screentime_core::MinuteBucket;

#[derive(Default, Debug, PartialEq)]
pub(crate) struct Totals {
    pub writes: u64,
    pub rows: usize,
    pub focused: u64,
}

impl BucketSink for &mut Totals {
    fn write_minute_buckets(&mut self, buckets: &[MinuteBucket]) -> Result<(), CollectorError> {
        self.writes += 1;
        self.rows += buckets.len();
        for b in buckets {
            assert!(b.focused_s + b.visible_s + b.hidden_s + b.background_s <= 60);
            self.focused += u64::from(b.focused_s);
        }
        Ok(())
    }
}

use crate::{scenarios::Scenario, Calls, Meter};
use anyhow::{ensure, Result};
use chrono::Utc;
use screentime_storage::{QueryGranularity, Storage};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.0) {
            eprintln!("temporary database cleanup failed: {err}");
        }
    }
}

struct Database<'a> {
    db: Storage,
    dir: &'a Path,
    calls: &'a Calls,
    last_tick: u64,
    totals: Totals,
    write_time: Duration,
    rollup_time: Duration,
    rollups: u64,
    peaks: [u64; 3],
    failure: Option<String>,
}

impl Database<'_> {
    fn persist(&mut self, rows: &[MinuteBucket]) -> Result<()> {
        // Complete minutes close every 60 simulated seconds; shutdown closes the last one early.
        let tick = self.calls.idle.get() - 1;
        ensure!(
            tick == ((self.totals.writes + 1) * 60).min(self.last_tick),
            "unexpected write tick {tick}"
        );
        let start = Instant::now();
        self.db.write_minute_buckets(rows)?;
        self.write_time += start.elapsed();
        (&mut self.totals).write_minute_buckets(rows)?;
        // Accelerate the 15-minute maintenance cadence independently of host speed.
        if self.totals.writes.is_multiple_of(15) {
            let start = Instant::now();
            self.db.refresh_dirty(&Utc)?;
            self.rollup_time += start.elapsed();
            self.rollups += 1;
        }
        for (peak, file) in
            self.peaks
                .iter_mut()
                .zip(["sample.db", "sample.db-wal", "sample.db-shm"])
        {
            let size = match fs::metadata(self.dir.join(file)) {
                Ok(m) => m.len(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
                Err(e) => return Err(e.into()),
            };
            *peak = (*peak).max(size);
        }
        Ok(())
    }
}

impl BucketSink for &mut Database<'_> {
    fn write_minute_buckets(&mut self, b: &[MinuteBucket]) -> Result<(), CollectorError> {
        // Never replay a committed write if a subsequent measurement fails.
        if self.failure.is_none() {
            if let Err(e) = self.persist(b) {
                self.failure = Some(e.to_string());
            }
        }
        match &self.failure {
            Some(e) => Err(CollectorError::Sink(e.clone())),
            None => Ok(()),
        }
    }
}

pub(crate) fn measure_storage(s: Scenario, expected: &Totals) -> Result<()> {
    let root =
        std::env::temp_dir().join(format!("screentime-perf-{}-{}", std::process::id(), s.name));
    fs::create_dir(&root)?;
    let scratch = Scratch(root);
    let file = scratch.0.join("sample.db");
    drop(Storage::open(&file)?);
    let empty = fs::metadata(&file)?.len();
    let calls = Calls::default();
    let mut sink = Database {
        db: Storage::open(&file)?,
        dir: &scratch.0,
        calls: &calls,
        last_tick: s.ticks - 1,
        totals: Totals::default(),
        write_time: Duration::ZERO,
        rollup_time: Duration::ZERO,
        rollups: 0,
        peaks: [0; 3],
        failure: None,
    };
    crate::collect(s, &Meter::new(false, s.ticks), &calls, &mut sink)?;
    ensure!(
        &sink.totals == expected && sink.totals.writes == s.ticks / 60,
        "inconsistent SQLite writes"
    );
    for level in [
        QueryGranularity::Minute,
        QueryGranularity::Hour,
        QueryGranularity::Day,
    ] {
        let rows = sink.db.query_range(level, 0, s.ticks as i64, None)?;
        ensure!(
            rows.iter().map(|r| r.focused_s).sum::<u64>() == expected.focused,
            "wrong persisted focus total at {level:?}"
        );
    }
    ensure!(
        sink.db.refresh_dirty(&Utc)? == 0,
        "benchmark left dirty rollups behind"
    );
    drop(sink.db);
    let closed = fs::metadata(&file)?.len();
    println!("sqlite {} writes={} write_ms={:.3} rollups={} rollup_ms={:.3} peak_db_wal_shm_B={:?} empty_B={empty} closed_B={closed} growth_B={}",s.name,expected.writes,sink.write_time.as_secs_f64()*1000.0,sink.rollups,sink.rollup_time.as_secs_f64()*1000.0,sink.peaks,closed-empty);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_backed_quarter_hour_matches_collector() {
        let s = Scenario {
            name: "test",
            windows: 2,
            processes: 4,
            ticks: 900,
        };
        measure_storage(
            s,
            &Totals {
                writes: 15,
                rows: 30,
                focused: 899,
            },
        )
        .unwrap();
    }
}
