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
        let age = (end.with_timezone(&Local).date_naive() - local.date_naive()).num_days();
        let day = (local.num_days_from_ce() as u64).wrapping_mul(2654435761) ^ o.seed;
        let hour = local.hour();
        let start_hour = if weekend { 10 } else { 8 } + (day % 3) as u32;
        let probability = if weekend { 31 } else { 53 } + (day % 32) as u32;
        if age % 29 == 12
            || !(start_hour..21).contains(&hour)
            || hour == 13
            || x % 100 >= u64::from(probability)
            || (hour == 16 && day % 3 == 1)
        {
            continue;
        }
        // Keep a stable foreground app for a work block, with short interruptions.
        let block = (day ^ (local.num_seconds_from_midnight() as u64 / 1200 * 73)) % 20;
        let active = match (weekend || hour >= 18, block) {
            (true, 0..=6) => 7,
            (true, 7..=10) => 3,
            (true, 11..=13) => 2,
            (false, 0..=6) => 0,
            (false, 7..=9) => 4,
            (false, 10..=11) => 5,
            (false, 12..=13) => 6,
            _ => 1,
        };
        let secondary = (active + 1 + (x as usize / 100 % 7)) % APPS.len();
        for (index, state) in [(active, 0), (secondary, 1 + (x / 2000 % 3) as usize)] {
            // An observed background-only day is different from a gap.
            if age % 23 == 9 && state == 0 {
                continue;
            }
            let (name, base, mb, _, _) = APPS[index];
            let exe_path = executable(name);
            let mut seconds = [0; 4];
            seconds[state] = 60;
            let cpu = base * (0.4 + (x % 120) as f64 / 100.) / if state == 0 { 1. } else { 4. };
            batch.push(MinuteBucket {
                app_id: AppId::from_exe_path(&exe_path),
                exe_path,
                minute_ts: ts,
                focused_s: seconds[0],
                visible_s: seconds[1],
                hidden_s: seconds[2],
                background_s: seconds[3],
                cpu_sum: cpu * 20.,
                cpu_n: 20,
                gpu_sum: 0.,
                gpu_n: 0,
                mem_sum: (mb + x % 125) * 1048576 * 20,
                mem_n: 20,
                energy_est_mwh: if !(12..18).contains(&hour) {
                    cpu * 9.
                } else {
                    0.
                },
            });
        }
        if batch.len() >= 1440 {
            db.write_minute_buckets(&batch)?;
            batch.clear();
        }
    }
    db.write_minute_buckets(&batch)?;
    db.prune_old_minutes(&Local, end, DEFAULT_MINUTE_RETENTION_DAYS)?;
    for (name, _, _, rgb, mask) in APPS {
        db.save_icon(&AppId::from_exe_path(&executable(name)), &glyph(rgb, mask))?;
    }
    db.backup_to(&o.db)?;
    // SQLite backups from memory can leave new files in rollback-journal mode.
    drop(Storage::open(&o.db)?);
    println!("Synthetic data written to {}", o.db.display());
    Ok(())
}

// Synthetic executable identities and original 7 × 7 pictograms.
type Profile = (&'static str, f64, u64, [u8; 3], [u8; 7]);
const APPS: [Profile; 8] = [
    (
        "Visual Studio Code",
        5.4,
        925,
        [28, 125, 208],
        [3, 13, 49, 65, 49, 13, 3],
    ),
    (
        "Chrome",
        7.8,
        1420,
        [40, 139, 95],
        [28, 34, 73, 85, 73, 34, 28],
    ),
    ("Spotify", 1.1, 210, [26, 152, 80], [0, 60, 2, 56, 4, 24, 0]),
    (
        "Discord",
        3.3,
        410,
        [91, 98, 226],
        [34, 62, 127, 85, 127, 34, 0],
    ),
    (
        "Figma",
        6.1,
        830,
        [162, 78, 201],
        [54, 54, 0, 54, 54, 0, 48],
    ),
    (
        "Windows Terminal",
        1.7,
        90,
        [58, 74, 98],
        [0, 32, 16, 8, 16, 39, 0],
    ),
    (
        "Notion",
        2.2,
        350,
        [55, 57, 66],
        [65, 97, 81, 73, 69, 67, 65],
    ),
    ("Steam", 4.3, 480, [29, 92, 146], [7, 5, 7, 8, 112, 80, 112]),
];
fn executable(name: &str) -> PathBuf {
    PathBuf::from(format!("C:/Synthetic/{name}/{name}.exe"))
}
fn glyph(rgb: [u8; 3], mask: [u8; 7]) -> screentime_core::AppIcon {
    let mut icon = [0; 4096];
    for (i, pixel) in icon.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % 32, i / 32);
        if x.abs_diff(x.clamp(7, 24)).pow(2) + y.abs_diff(y.clamp(7, 24)).pow(2) > 49 {
            continue;
        }
        let ink = (5..26).contains(&x)
            && (5..26).contains(&y)
            && mask[(y - 5) / 3] & (64 >> ((x - 5) / 3)) != 0;
        pixel[..3].copy_from_slice(if ink { &[255; 3] } else { &rgb });
        pixel[3] = 255;
    }
    icon
}
