//! Offline demo data. Never sample the real desktop.
use anyhow::{ensure, Result};
use chrono::{DateTime, Datelike, Local, TimeDelta, Timelike, Utc};
use screentime_core::{AppId, MinuteBucket};
use screentime_storage::{Reader, Storage, DEFAULT_MINUTE_RETENTION_DAYS};
use std::path::PathBuf;

#[derive(Debug, clap::Args)]
pub(crate) struct Options {
    /// Required separate output path.
    #[arg(long)]
    db: PathBuf,
    /// Replace an existing tracker database, including all history.
    #[arg(long)]
    force: bool,
    /// Number of days of synthetic history.
    #[arg(long,default_value_t=400,value_parser=clap::value_parser!(u16).range(1..=3660))]
    days: u16,
    /// Reproducible variation.
    #[arg(long, default_value_t = 42)]
    seed: u64,
    /// Exclusive reference instant (RFC3339, rounded down to the minute).
    #[arg(long)]
    at: Option<DateTime<Utc>>,
}

pub(crate) fn seed(o: Options) -> Result<()> {
    let end = o.at.unwrap_or_else(Utc::now);
    let start = end
        .checked_sub_signed(TimeDelta::days(i64::from(o.days)))
        .ok_or_else(|| anyhow::anyhow!("date out of range"))?;
    let _lock = crate::track::lock_tracker(&o.db)?;
    if o.db.metadata()?.len() > 0 {
        ensure!(
            o.force,
            "refusing to replace an existing database without --force"
        );
        Reader::open(&o.db)?;
    }
    let mut db = Storage::open_in_memory()?;
    let mut random = o.seed;
    let mut batch = Vec::with_capacity(1440);
    for minute in start.timestamp().div_euclid(60)..end.timestamp().div_euclid(60) {
        let ts = minute * 60;
        let local = DateTime::from_timestamp(ts, 0)
            .ok_or_else(|| anyhow::anyhow!("invalid demo instant"))?
            .with_timezone(&Local);
        random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
        let x = random >> 32;
        let weekend = local.weekday().number_from_monday() > 5;
        let hour = local.hour();
        if !(8..22).contains(&hour)
            || hour == 13
            || (weekend && hour < 11)
            || (i64::from(local.num_days_from_ce()) + i64::from(o.seed as u32)).rem_euclid(17) == 0
            || x % 10 < 2
        {
            continue;
        }
        let name = match (hour, weekend, x % 6) {
            (_, _, 0) => "Chat",
            (18.., _, _) | (_, true, _) => "Cinema",
            (_, _, 1) => "Browser",
            _ => "Editor",
        };
        let exe_path = PathBuf::from(format!("C:/Synthetic/{name}.exe"));
        let cpu = (x % 350 + 5) as f64 / 10.;
        batch.push(MinuteBucket {
            app_id: AppId::from_exe_path(&exe_path),
            exe_path,
            minute_ts: ts,
            focused_s: 60,
            visible_s: 0,
            hidden_s: 0,
            background_s: 0,
            cpu_sum: cpu * 20.,
            cpu_n: 20,
            gpu_sum: 0.,
            gpu_n: 0,
            mem_sum: (100 + x % 900) * 1048576 * 20,
            mem_n: 20,
            energy_est_mwh: if hour < 12 { cpu * 2. } else { 0. },
        });
        let exe_path = PathBuf::from("C:/Synthetic/Music.exe");
        let state = (x / 100) % 3;
        batch.push(MinuteBucket {
            app_id: AppId::from_exe_path(&exe_path),
            exe_path,
            minute_ts: ts,
            focused_s: 0,
            visible_s: if state == 0 { 60 } else { 0 },
            hidden_s: if state == 1 { 60 } else { 0 },
            background_s: if state == 2 { 60 } else { 0 },
            cpu_sum: 12.,
            cpu_n: 20,
            gpu_sum: 0.,
            gpu_n: 0,
            mem_sum: 160 * 1048576 * 20,
            mem_n: 20,
            energy_est_mwh: if hour < 12 { 1. } else { 0. },
        });
        if batch.len() == 1440 {
            db.write_minute_buckets(&batch)?;
            batch.clear();
        }
    }
    db.write_minute_buckets(&batch)?;
    db.prune_old_minutes(&Local, end, DEFAULT_MINUTE_RETENTION_DAYS)?;
    db.backup_to(&o.db)?;
    // SQLite backups from memory can leave new files in rollback-journal mode.
    drop(Storage::open(&o.db)?);
    println!("Synthetic data written to {}", o.db.display());
    Ok(())
}
