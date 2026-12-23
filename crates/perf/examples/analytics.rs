//! Run against a separate 400-day demo database. Reports median and p95 microseconds.
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Local, Utc};
use screentime_analytics::{heatmap, rank, summary, timeline, Metric, Window};
use screentime_core::{Period, WeekStart};
use screentime_storage::{QueryGranularity, Reader};
use std::{hint::black_box, path::Path, time::Instant};

fn measure<T>(label: &str, mut sample: impl FnMut() -> Result<T>) -> Result<()> {
    let mut times = Vec::new();
    for _ in 0..21 {
        let start = Instant::now();
        black_box(sample()?);
        times.push(start.elapsed().as_secs_f64() * 1e6);
    }
    times.sort_by(f64::total_cmp);
    println!("{label} median {:.2} p95 {:.2} us", times[10], times[19]);
    Ok(())
}
fn main() -> Result<()> {
    let file = std::env::args_os()
        .nth(1)
        .context("expected path to demo")?;
    let reader = Reader::open(Path::new(&file))?;
    let at = "2025-03-14T11:59:00Z".parse::<DateTime<Utc>>()?;
    let w = Window::new(Period::Year, at, WeekStart::Monday);
    let span = w.ranges(&Local)?;
    let range = span.previous.start..span.current.end;
    let rows = reader.snapshot(range.clone())?;
    ensure!(
        rows.windows(2).all(|pair| {
            let [a, b] = pair else { return false };
            (a.start, &a.app_id) < (b.start, &b.app_id)
        }),
        "duplicate or out-of-order snapshot observation"
    );
    let totals = summary(&rows);
    let by_day = reader.query_range(QueryGranularity::Day, range.start, range.end, None)?;
    ensure!(
        totals.focused_s > 0 && totals.focused_s == by_day.iter().map(|r| r.focused_s).sum::<u64>(),
        "demo rollup mismatch"
    );
    ensure!(
        rows.iter().any(|r| r.seconds == 3600) && rows.iter().any(|r| r.seconds == 60),
        "missing one resolution"
    );
    let top = rank(&rows, Metric::Focused, 5);
    let id = &top.first().context("empty demo")?.0;
    println!(
        "{} observations, {} focused seconds",
        rows.len(),
        totals.focused_s
    );
    measure("snapshot+summary", || {
        Ok(summary(&reader.snapshot(range.clone())?))
    })?;
    measure("summary", || Ok(summary(&rows)))?;
    for period in [
        Period::Hour,
        Period::Day,
        Period::Week,
        Period::Month,
        Period::Year,
    ] {
        let window = Window::new(period, at, WeekStart::Monday);
        let current = window.ranges(&Local)?.current;
        let points = window.series(&Local, &rows)?;
        ensure!(!points.is_empty(), "empty {period:?} demo");
        measure(&format!("{period:?} read+series"), || {
            Ok(window.series(&Local, &reader.snapshot(current.clone())?)?)
        })?;
    }
    measure("top5", || Ok(rank(&rows, Metric::Focused, 5)))?;
    measure("detail", || Ok(w.detail(&Local, &rows, id)?))?;
    measure("heatmap", || Ok(heatmap(&Local, at, &rows)?))?;
    measure("timeline", || Ok(timeline(&Local, at, &rows)?))?;
    #[cfg(windows)]
    icons()?;
    Ok(())
}

#[cfg(windows)]
fn icons() -> Result<()> {
    use screentime_core::{AppId, MinuteBucket};
    use screentime_probe::{IconProbe, WindowsIconProbe};
    use screentime_storage::Storage;
    let path = std::path::PathBuf::from(std::env::var_os("SystemRoot").context("Windows root")?)
        .join("explorer.exe");
    let start = Instant::now();
    let icon = WindowsIconProbe
        .icon(&path)
        .context("Explorer icon unavailable")?;
    println!("first extraction {:?}", start.elapsed());
    measure("uncached extraction", || {
        WindowsIconProbe.icon(&path).context("missing icon")
    })?;
    let db = std::env::temp_dir().join(format!(
        "icon-perf-{}-{}.db",
        std::process::id(),
        Utc::now().timestamp_micros()
    ));
    std::fs::File::create_new(&db)?;
    let batch: Vec<_> = (0..100)
        .map(|n| {
            let exe_path = std::path::PathBuf::from(format!("C:/Synthetic/icon{n}.exe"));
            MinuteBucket {
                app_id: AppId::from_exe_path(&exe_path),
                exe_path,
                minute_ts: 0,
                focused_s: 0,
                visible_s: 1,
                hidden_s: 0,
                background_s: 0,
                cpu_sum: 0.,
                cpu_n: 0,
                mem_sum: 0,
                mem_n: 0,
                gpu_sum: 0.,
                gpu_n: 0,
                energy_est_mwh: 0.,
            }
        })
        .collect();
    Storage::open(&db)?.write_minute_buckets(&batch)?;
    let before = db.metadata()?.len();
    let mut writer = Storage::open(&db)?;
    for b in &batch {
        writer.save_icon(&b.app_id, &icon)?;
    }
    drop(writer);
    println!("100 icons: {} bytes growth", db.metadata()?.len() - before);
    let reader = Reader::open(&db)?;
    measure("cached icon", || {
        reader
            .icon(&batch[0].app_id)?
            .context("missing cached icon")
    })?;
    drop(reader);
    std::fs::remove_file(db)?;
    Ok(())
}
