//! Public analytics contracts.
use screentime_analytics::*;
use screentime_core::{
    usage::{Totals, UsageRow},
    AppId,
};

fn row(name: &str, start: i64, focus: u64) -> UsageRow {
    UsageRow {
        app_id: AppId::from_exe_path(name.as_ref()),
        start,
        seconds: 60,
        totals: Totals {
            focused_s: focus,
            ..Totals::default()
        },
    }
}
#[test]
fn weighted_summary() {
    assert_eq!(summary(&[]), Totals::default());
    let mut a = row("a", 0, 40);
    a.totals.cpu_sum = 1000.;
    a.totals.cpu_n = 100;
    a.totals.mem_sum = 200;
    a.totals.mem_n = 2;
    let mut b = row("b", 0, 20);
    b.totals.cpu_sum = 90.;
    b.totals.cpu_n = 1;
    b.totals.energy_est_mwh = 2.;
    let t = summary(&[a, b]);
    assert_eq!(t.focused_s, 60);
    assert_eq!(t.energy_est_mwh, 2.);
    assert!((Metric::Cpu.value(&t).unwrap() - 10.7920792).abs() < 1e-6);
    assert_eq!(Metric::Memory.value(&t), Some(100.));
    assert_eq!(Metric::Gpu.value(&t), None);
}

use chrono::{TimeZone, Utc};
use screentime_core::{Period, WeekStart};
#[test]
fn previous_calendar_period() {
    let jan = Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap();
    let p = Window::new(Period::Month, jan, WeekStart::Monday);
    let bounds = p.ranges(&Utc).unwrap();
    assert_eq!(
        bounds.previous.start,
        Utc.with_ymd_and_hms(2024, 12, 1, 0, 0, 0)
            .unwrap()
            .timestamp()
    );
    let rows = [
        row("a", jan.timestamp() - 60, 20),
        row("a", jan.timestamp(), 30),
        row("a", bounds.current.end, 40),
    ];
    let c = bounds.compare(&rows);
    assert_eq!(c.change(Metric::Focused), Some((10., Some(50.))));
    assert_eq!(c.change(Metric::Visible), Some((0., None)));
    assert_eq!(c.change(Metric::Gpu), None);
}

#[test]
fn sparse_series_and_dst() {
    use chrono_tz::America::New_York as ny;
    let at = Utc.with_ymd_and_hms(2024, 2, 29, 12, 0, 0).unwrap();
    for (period, n) in [
        (Period::Hour, 60),
        (Period::Day, 24),
        (Period::Week, 7),
        (Period::Month, 29),
        (Period::Year, 12),
    ] {
        let w = Window::new(period, at, WeekStart::Sunday);
        assert!(w.series(&Utc, &[]).unwrap().is_empty());
        let points = w.series(&Utc, &[row("a", at.timestamp(), 42)]).unwrap();
        assert_eq!(points.len(), n);
        assert_eq!(
            points.iter().filter(|p| p.totals.focused_s == 42).count(),
            1
        );
        assert!(points
            .windows(2)
            .all(|p| p[0].range.end == p[1].range.start));
    }
    for (m, d, n) in [(3, 10, 23), (11, 3, 25)] {
        let at = Utc.with_ymd_and_hms(2024, m, d, 5, 0, 0).unwrap();
        let w = Window::new(Period::Day, at, WeekStart::Monday);
        let points = w
            .series(
                &ny,
                &[
                    row("a", at.timestamp(), 12),
                    row("a", at.timestamp() + 3600, 23),
                ],
            )
            .unwrap();
        assert_eq!(points.len(), n);
        assert_eq!(points[usize::from(m == 11)].totals.focused_s, 12);
        assert_eq!(points[1 + usize::from(m == 11)].totals.focused_s, 23);
    }
    let mut old = row("a", at.timestamp(), 120);
    old.seconds = 3600;
    let points = Window::new(Period::Hour, at, WeekStart::Monday)
        .series(&Utc, &[old])
        .unwrap();
    assert_eq!(points.len(), 1);
}

#[test]
fn rank_by_metric_after_grouping() {
    let a = row("a", 0, 20);
    let mut b = row("b", 0, 30);
    b.totals.gpu_sum = 32.;
    b.totals.gpu_n = 2;
    let rows = [b.clone(), a.clone(), row("a", 60, 10)];
    assert_eq!(rank(&rows, Metric::Focused, 1)[0].0, a.app_id);
    assert_eq!(rank(&rows, Metric::Gpu, 5), vec![(b.app_id, 16.)]);
    assert!(rank(&rows, Metric::Cpu, 1).is_empty());
    assert!(rank(&rows, Metric::Focused, 0).is_empty());
}

#[test]
fn detail_filters_other_apps_and_compares() {
    let a = row("a", 0, 30);
    let rows = [row("a", -60, 10), row("b", 0, 30), a.clone()];
    let w = Window::new(
        Period::Hour,
        chrono::DateTime::UNIX_EPOCH,
        WeekStart::Monday,
    );
    let d = w.detail(&Utc, &rows, &a.app_id).unwrap();
    assert_eq!(
        d.comparison.change(Metric::Focused),
        Some((20., Some(200.)))
    );
    assert_eq!(d.series[0].totals.focused_s, 30);
}

#[test]
fn heatmap_uses_local_dates_and_exactly_365_days() {
    let tz = chrono_tz::Asia::Kolkata;
    let at = Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap();
    let t = at.timestamp() - 19800;
    let cells = heatmap(
        &tz,
        at,
        &[
            row("a", t - 365 * 86400, 9),
            row("b", t - 60, 20),
            row("a", t, 40),
        ],
    )
    .unwrap();
    assert_eq!(cells.len(), 365);
    assert_eq!(cells[0].0.to_string(), "2024-01-03");
    assert_eq!(cells[0].1.focused_s, 0);
    assert_eq!(cells[363].1.focused_s, 20);
    assert_eq!(cells[364].1.focused_s, 40);
    assert!(heatmap(&tz, at, &[]).unwrap().is_empty());
}

#[test]
fn timeline_preserves_concurrency_and_coarse_precision() {
    let mut b = row("b", 0, 0);
    b.seconds = 3600;
    b.totals.hidden_s = 3600;
    let a = row("a", 0, 50);
    let rows = [row("x", -60, 1), b.clone(), a.clone(), row("x", 86400, 1)];
    let day = timeline(&Utc, chrono::DateTime::UNIX_EPOCH, &rows).unwrap();
    assert_eq!(day, vec![&a, &b]);
}
