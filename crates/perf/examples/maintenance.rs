//! Compare one changed minute against full historical rollups in isolated WAL files.
use anyhow::{ensure, Result};
use chrono::Utc;
use screentime_core::{AppId, MinuteBucket};
use screentime_storage::{QueryGranularity, Storage};
use std::time::Instant;
fn main() -> Result<()> {
    for days in [30, 365, 1095] {
        let path = std::env::temp_dir().join(format!(
            "maintenance-{}-{days}-{}.db",
            std::process::id(),
            Utc::now().timestamp_micros()
        ));
        std::fs::File::create_new(&path)?;
        let mut db = Storage::open(&path)?;
        let mut b = MinuteBucket {
            app_id: AppId::from_raw_path("fixture"),
            exe_path: "fixture".into(),
            minute_ts: 0,
            focused_s: 30,
            visible_s: 0,
            hidden_s: 0,
            background_s: 0,
            cpu_sum: 8.,
            cpu_n: 2,
            mem_sum: 0,
            mem_n: 0,
            gpu_sum: 0.,
            gpu_n: 0,
            energy_est_mwh: 0.,
        };
        let data: Vec<_> = (0..days * 24)
            .map(|h| {
                b.minute_ts = h * 3600;
                b.clone()
            })
            .collect();
        db.write_minute_buckets(&data)?;
        db.refresh_dirty(&Utc)?;
        b.minute_ts += 60;
        db.write_minute_buckets(&[b])?;
        drop(db);
        let mut db = Storage::open(&path)?;
        let start = Instant::now();
        let changed = db.refresh_dirty(&Utc)?;
        let delta = start.elapsed();
        ensure!(changed == 2 && db.refresh_dirty(&Utc)? == 0);
        let inc = db.query_range(QueryGranularity::Day, 0, i64::MAX, None)?;
        let start = Instant::now();
        db.rollup_minutes_to_hours(&Utc)?;
        let full = db.rollup_hours_to_days(&Utc)?;
        let cost = start.elapsed();
        ensure!(inc == db.query_range(QueryGranularity::Day, 0, i64::MAX, None)?);
        println!("{days} days incremental {delta:?} full {cost:?} day writes {full}");
        drop(db);
        std::fs::remove_file(path)?;
    }
    Ok(())
}
