//! Native Slint dashboard for an explicitly selected synthetic fixture.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod charts;
mod generated {
    #![allow(missing_docs, clippy::all, clippy::unwrap_used, clippy::expect_used)]
    slint::include_modules!();
}
use chrono::{Local, Utc};
use generated::{Share, SpikeWindow};
use screentime_analytics::{rank, Metric, Window};
use screentime_core::{display_name_from_path, Period, WeekStart};
use slint::ComponentHandle;
use std::path::Path;

struct Dashboard {
    dates: String,
    time: String,
    delta: String,
    bars: [String; 4],
    peak: i32,
    shares: Vec<(String, String, String)>,
}

fn load(path: &Path, width: f64, height: f64, diameter: f64) -> anyhow::Result<Dashboard> {
    let reader = screentime_storage::Reader::open(path)?;
    // Match the fixed seed-demo reference in docs/perf.md.
    let at = "2026-12-18T12:00:00Z".parse::<chrono::DateTime<Utc>>()?;
    let week = Window::new(Period::Week, at, WeekStart::Monday);
    let ranges = week.ranges(&Local)?;
    let rows = reader.snapshot(ranges.previous.start..ranges.current.end)?;
    let totals = ranges.compare(&rows);
    let seconds = totals.current.focused_s;
    anyhow::ensure!(seconds > 0, "No screen time for the demo week");
    let delta = totals
        .change(Metric::Focused)
        .and_then(|(_, pct)| pct)
        .map_or_else(|| "—".to_owned(), |p| format!("{p:+.1}% vs previous week"));
    let points = week.series(&Local, &rows)?;
    let (bars, peak) = charts::bars(&points, width, height);
    let current = &rows[rows.partition_point(|r| r.start < ranges.current.start)..];
    let mut apps: Vec<_> = rank(current, Metric::Focused, usize::MAX)
        .into_iter()
        .filter(|(_, v)| *v > 0.)
        .map(|(id, v)| {
            (
                display_name_from_path(Path::new(id.as_str())),
                v / seconds as f64,
            )
        })
        .collect();
    if apps.len() > 4 {
        let rest = apps.drain(3..).map(|(_, v)| v).sum();
        apps.push(("Other".into(), rest));
    }
    let fractions: Vec<_> = apps.iter().map(|(_, v)| *v).collect();
    let shares = apps
        .into_iter()
        .zip(charts::donut(&fractions, diameter))
        .map(|((name, v), path)| (name, format!("{:.1}%", 100. * v), path))
        .collect();
    Ok(Dashboard {
        dates: "14 – 20 Dec 2026".into(),
        time: format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
        delta,
        bars,
        peak: peak as i32,
        shares,
    })
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    anyhow::ensure!(
        args.next().as_deref() == Some(std::ffi::OsStr::new("--db")),
        "Specify --db <seeded file>"
    );
    let db = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("Missing demo path"))?;
    if std::env::var_os("SLINT_BACKEND").is_none() {
        slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select()?;
    }
    let ui = SpikeWindow::new()?;
    let weak = ui.as_weak();
    let (w, h, d) = (ui.get_plot_w(), ui.get_plot_h(), ui.get_diameter());
    std::thread::Builder::new()
        .name("dashboard".into())
        .spawn(move || {
            let result = load(Path::new(&db), w.into(), h.into(), d.into());
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = weak.upgrade() else { return };
                match result {
                    Ok(data) => {
                        ui.set_dates(data.dates.into());
                        ui.set_time(data.time.into());
                        ui.set_delta(data.delta.into());
                        ui.set_peak(data.peak);
                        ui.set_bars(data.bars.map(Into::into).as_slice().into());
                        let shares: Vec<_> = data
                            .shares
                            .into_iter()
                            .map(|(name, value, path)| Share {
                                name: name.into(),
                                value: value.into(),
                                path: path.into(),
                            })
                            .collect();
                        ui.set_shares(shares.as_slice().into());
                        ui.set_ready(true);
                    }
                    Err(e) => ui.set_message(format!("Could not load demo · {e}").into()),
                }
            });
        })?;
    ui.run()?;
    Ok(())
}
