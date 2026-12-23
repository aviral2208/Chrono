//! Repeatable calendar and retention check on fresh, temporary databases.
use anyhow::{ensure, Result};
use chrono::{TimeDelta, TimeZone, Utc};
use chrono_tz::{America::New_York, Asia::Kolkata, Australia::Lord_Howe, Tz};
use screentime_analytics::{heatmap, rank, summary, timeline, Metric, Window};
use screentime_core::{AppId, MinuteBucket, Period, WeekStart};
use screentime_storage::{QueryGranularity, Reader, Storage};

fn check_visibility() -> Result<()> {
    use screentime_core::{classify, Hwnd, Rect, UsageState, WindowInfo};
    let window = |n: usize, exe: &str, left, right| WindowInfo {
        hwnd: Hwnd(n as u64),
        pid: n as u32,
        exe_path: exe.into(),
        title: String::new(),
        rect: Rect {
            left,
            right,
            top: -20,
            bottom: 80,
        },
        z_order_index: n,
        is_minimized: false,
        is_cloaked: false,
        is_maximized: false,
    };
    let mut windows = [
        window(1, "front.exe", -100, 0),
        window(2, "front.exe", 0, 100),
        window(3, "behind.exe", -100, 100),
    ];
    let app = |name: &str| AppId::from_exe_path(name.as_ref());
    let running = [app("worker.exe")];
    let sample =
        |windows: &[WindowInfo], background| classify(windows, Some(Hwnd(1)), &running, background);
    let states = sample(&windows, true);
    ensure!(states.len() == 3 && states[&app("front.exe")] == UsageState::Focused);
    ensure!(states[&running[0]] == UsageState::Background);
    ensure!(states[&app("behind.exe")] == UsageState::Hidden);
    windows[1].rect.left = 1;
    let visible = sample(&windows, false);
    ensure!(
        visible[&app("behind.exe")] == UsageState::Visible && !visible.contains_key(&running[0])
    );
    windows[1].rect.left = 0;
    windows[1].is_cloaked = true;
    ensure!(sample(&windows, false)[&app("behind.exe")] == UsageState::Visible);
    println!("Focus, multi-PID, tiled coverage, one-pixel gap, cloak and background reconciled");
    Ok(())
}

fn main() -> Result<()> {
    check_visibility()?;
    for (zone, month, day, minutes) in [
        (Lord_Howe, 4, 7, 1470),
        (Lord_Howe, 10, 6, 1410),
        (New_York, 3, 10, 1380),
        (New_York, 11, 3, 1500),
        (Kolkata, 2, 29, 1440),
        (Kolkata, 12, 31, 1440),
    ] {
        check_day(zone, month, day, minutes)?;
    }
    Ok(())
}

fn check_day(zone: Tz, month: u32, day: u32, minutes: i64) -> Result<()> {
    let at = zone
        .with_ymd_and_hms(2024, month, day, 12, 0, 0)
        .single()
        .ok_or_else(|| anyhow::anyhow!("invalid date"))?
        .with_timezone(&Utc);
    let (start, end) = Period::Day.bounds_in_tz(&zone, at, WeekStart::Monday)?;
    ensure!((end - start).num_minutes() == minutes);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("accuracy.db");
    let mut db = Storage::open(&path)?;
    let rows: Vec<_> = (0..minutes)
        .map(|i| {
            let exe = if i % 2 == 0 { "one.exe" } else { "two.exe" };
            MinuteBucket {
                app_id: AppId::from_exe_path(exe.as_ref()),
                exe_path: exe.into(),
                minute_ts: start.timestamp() + i * 60,
                focused_s: 60,
                visible_s: 0,
                hidden_s: 0,
                background_s: 0,
                cpu_sum: 10.,
                cpu_n: 1,
                mem_sum: 100,
                mem_n: 1,
                gpu_sum: 0.,
                gpu_n: 0,
                energy_est_mwh: 0.5,
            }
        })
        .collect();
    db.write_minute_buckets(&rows)?;
    drop(db);
    // A restart with pending minutes must not duplicate or drop activity.
    let mut db = Storage::open(&path)?;
    let reader = Reader::open(&path)?;
    let expected = (minutes * 60) as u64;
    for stage in ["pending", "rolled up", "pruned"] {
        match stage {
            "rolled up" => {
                db.refresh_dirty(&zone)?;
                ensure!(db.refresh_dirty(&zone)? == 0);
            }
            "pruned" => {
                ensure!(db.prune_old_minutes(&zone, end + TimeDelta::days(3), 1)? == rows.len());
            }
            _ => {}
        }
        let data = reader.snapshot(start.timestamp()..end.timestamp())?;
        let totals = summary(&data);
        ensure!(
            totals.focused_s == expected
                && totals.cpu_n == minutes as u64
                && totals.energy_est_mwh == minutes as f64 / 2.
        );
        let points = Window::new(Period::Day, at, WeekStart::Monday).series(&zone, &data)?;
        ensure!(points
            .iter()
            .all(|p| p.totals.focused_s == (p.range.end - p.range.start) as u64));
        for point in &points {
            let part = reader.snapshot(point.range.clone())?;
            ensure!(summary(&part) == point.totals);
            if stage == "pruned" {
                ensure!(part
                    .iter()
                    .all(|r| i64::from(r.seconds) == point.range.end - point.range.start));
            }
        }
        ensure!(
            rank(&data, Metric::Focused, 2)
                .iter()
                .map(|r| r.1 as u64)
                .sum::<u64>()
                == expected
        );
        ensure!(
            timeline(&zone, at, &data)?
                .iter()
                .map(|r| r.totals.focused_s)
                .sum::<u64>()
                == expected
        );
        ensure!(heatmap(&zone, at, &data)?
            .last()
            .is_some_and(|r| r.1 == totals));
        let sql = reader.query_range(
            QueryGranularity::Fresh,
            start.timestamp(),
            end.timestamp(),
            None,
        )?;
        ensure!(sql.iter().map(|r| r.focused_s).sum::<u64>() == expected);
    }
    println!("{zone} 2024-{month:02}-{day:02} {minutes} minutes reconciled across all stages");
    Ok(())
}
