use crate::{
    charts,
    generated::{Bucket, Summary},
};
use chrono::{DateTime, Local, Utc};
use screentime_analytics::{rank, Metric, Window};
use screentime_core::{AppIcon, Period, WeekStart};
use screentime_storage::Reader;
use std::collections::HashSet;

pub(crate) const PERIODS: [Period; 5] = [
    Period::Hour,
    Period::Day,
    Period::Week,
    Period::Month,
    Period::Year,
];
#[derive(Clone, Copy)]
pub(crate) struct Request {
    pub period: usize,
    pub at: DateTime<Utc>,
    pub today: DateTime<Utc>,
    pub mask: u8,
    pub direction: i32,
    pub revision: u64,
}
impl Request {
    pub fn window(self) -> Window {
        Window::new(PERIODS[self.period], self.at, WeekStart::Monday)
    }
    // Follow a current period across boundaries, leaving historical anchors alone.
    pub fn advance(&mut self, now: DateTime<Utc>) {
        if self
            .window()
            .ranges(&Local)
            .is_ok_and(|r| r.current.contains(&self.today.timestamp()))
        {
            self.at = now;
        }
        self.today = now;
        self.direction = 0;
        self.revision += 1;
    }

    pub fn navigate(&mut self, action: i32) -> anyhow::Result<()> {
        let ranges = self.window().ranges(&Local)?;
        let previous = self.at;
        match action {
            0..=4 => self.period = action as usize,
            5 => self.at = instant(ranges.current.start - 1)?,
            6 => self.at = instant(ranges.current.end)?.min(self.today),
            7 => self.at = self.today,
            31..=34 => {
                self.at = self.today;
                self.period = (action - 30) as usize;
                self.mask = 1;
            }
            _ => self.mask = (action - 10) as u8,
        }
        self.direction = match self.at.cmp(&previous) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Greater => 1,
            std::cmp::Ordering::Equal => 0,
        };
        self.revision += 1;
        Ok(())
    }
}
pub(crate) struct Row {
    pub name: String,
    pub path: String,
    pub icon: Option<AppIcon>,
    pub time: String,
    pub fraction: f32,
}
#[derive(Default)]
pub(crate) struct Dashboard {
    pub summary: Summary,
    pub bars: Vec<Bucket>,
    pub apps: Vec<Row>,
    pub ticks: Vec<String>,
}
fn instant(sec: i64) -> anyhow::Result<DateTime<Utc>> {
    DateTime::from_timestamp(sec, 0).ok_or_else(|| anyhow::anyhow!("Date out of range"))
}
pub(crate) fn duration(s: u64) -> String {
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, s % 3600 / 60)
    } else if s >= 60 || s == 0 {
        format!("{}m", s / 60)
    } else {
        format!("{s}s")
    }
}
fn axis(s: u64) -> String {
    if s >= 3600 && s.is_multiple_of(3600) {
        format!("{}h", s / 3600)
    } else {
        duration(s)
    }
}
/// The fixture is immutable. Reuse owned rows when only the legend changes.
#[derive(Default)]
pub(crate) struct Snapshot {
    range: std::ops::Range<i64>,
    pub(crate) rows: Vec<screentime_core::usage::UsageRow>,
}
pub(crate) fn load(db: &Reader, q: Request, snapshot: &mut Snapshot) -> anyhow::Result<Dashboard> {
    let window = q.window();
    let ranges = window.ranges(&Local)?;
    let start = instant(ranges.current.start)?.with_timezone(&Local);
    let end = instant(ranges.current.end - 1)?.with_timezone(&Local);
    let mut out = Dashboard::default();
    let s = &mut out.summary;
    s.current = ranges.current.contains(&q.today.timestamp());
    s.dates = match q.period {
        0 => start.format("%d %b · %H:00").to_string(),
        1 => start.format("%d %b %Y").to_string(),
        2 => format!("{} – {}", start.format("%d %b"), end.format("%d %b %y")),
        3 => start.format("%B %Y").to_string(),
        _ => start.format("%Y").to_string(),
    }
    .into();
    let range = ranges.previous.start..ranges.current.end;
    if snapshot.range != range {
        snapshot.rows = db.snapshot(range.clone())?;
        snapshot.range = range;
    }
    let rows = snapshot.rows.as_slice();
    let current = &rows[rows.partition_point(|r| r.start < ranges.current.start)..];
    if current.is_empty() {
        s.previous = "No recorded usage".into();
        return Ok(out);
    }
    let comparison = ranges.compare(rows);
    let totals = &comparison.current;
    let focused = totals.focused_s;
    let days = current
        .iter()
        .map(|r| r.start)
        .collect::<HashSet<_>>()
        .into_iter()
        .filter_map(|t| DateTime::from_timestamp(t, 0))
        .map(|t| t.with_timezone(&Local).date_naive())
        .collect::<HashSet<_>>()
        .len()
        .max(1);
    s.hours = (focused / 3600).to_string().into();
    s.minutes = format!("{:02}", focused / 60 % 60).into();
    s.daily = duration(focused / days as u64).into();
    s.observed = format!("{} observed day{}", days, if days == 1 { "" } else { "s" }).into();
    s.previous = format!(
        "Previous period   {}",
        duration(comparison.previous.focused_s)
    )
    .into();
    let pct = comparison.change(Metric::Focused).and_then(|(_, p)| p);
    s.delta = pct
        .map_or_else(
            || "—".to_owned(),
            |v| {
                format!(
                    "{} {:.1}%",
                    if v < 0. {
                        "↓"
                    } else if v > 0. {
                        "↑"
                    } else {
                        "="
                    },
                    v.abs()
                )
            },
        )
        .into();
    s.change = if rows.len() == current.len() {
        s.previous = "No previous data".into();
        "No comparison available".to_owned()
    } else {
        let prev = comparison.previous.focused_s;
        format!(
            "{} {} vs previous period",
            duration(focused.abs_diff(prev)),
            if focused >= prev { "more" } else { "less" }
        )
    }
    .into();
    s.energy = if totals.energy_est_mwh > 0. {
        format!("{:.2}", totals.energy_est_mwh / 1000.)
    } else {
        "—".into()
    }
    .into();
    s.cpu = Metric::Cpu
        .value(totals)
        .map_or_else(|| "—".into(), |n| format!("{n:.1}%"))
        .into();
    s.ram = Metric::Memory
        .value(totals)
        .map_or_else(|| "—".into(), |n| format!("{:.0} MiB", n / 1048576.))
        .into();
    for (id, value) in rank(current, Metric::Focused, 8)
        .into_iter()
        .filter(|(_, v)| *v > 0.)
    {
        out.apps.push(Row {
            name: crate::apps::name(&id),
            path: id.as_str().into(),
            icon: db.icon(&id).ok().flatten(),
            time: duration(value as u64),
            fraction: value as f32 / focused as f32,
        });
    }
    s.concentration = if let Some(first) = out.apps.first() {
        format!("{:.1}% in {}", first.fraction * 100., first.name)
    } else {
        "No focused apps".into()
    }
    .into();
    let points = window.series(&Local, rows)?;
    let mut observed = Vec::new();
    let mut max_time = 0;
    let mut peak = None;
    let mut sum = 0;
    let mut count = 0;
    s.coarse =
        q.period == 0 && points.len() == 1 && points[0].range.end - points[0].range.start > 60;
    for (i, p) in points.iter().enumerate() {
        let t = &p.totals;
        let present = current
            .get(current.partition_point(|r| r.start < p.range.start))
            .is_some_and(|r| r.start < p.range.end);
        observed.push(present.then_some(t.focused_s as f64));
        let local = instant(p.range.start)?.with_timezone(&Local);
        let label = local
            .format(["%H:%M", "%H:%M", "%a", "%d", "%b"][q.period])
            .to_string();
        if present && peak.as_ref().is_none_or(|(v, _)| t.focused_s > *v) {
            peak = Some((t.focused_s, label.clone()));
        }
        let states = [t.focused_s, t.visible_s, t.hidden_s, t.background_s];
        let shown =
            std::array::from_fn::<_, 4, _>(|j| if q.mask & (1 << j) != 0 { states[j] } else { 0 });
        let combined = shown.iter().sum::<u64>();
        max_time = max_time.max(combined);
        sum += combined;
        count += u64::from(present);
        let tip = if present {
            format!("{label}    ·    {}\nFocused    {}\nVisible       {}\nHidden      {}\nBackground   {}",duration(combined),duration(states[0]),duration(states[1]),duration(states[2]),duration(states[3]))
        } else {
            format!("{label}   ·   No data")
        };
        out.bars.push(Bucket {
            label: if i % points.len().div_ceil(8) == 0 {
                label.into()
            } else {
                Default::default()
            },
            tip: tip.into(),
            present,
            today: p.range.contains(&q.today.timestamp()),
            a: shown[0] as f32,
            b: shown[1] as f32,
            c: shown[2] as f32,
            d: shown[3] as f32,
        });
    }
    let ceiling = charts::ceiling(max_time);
    s.ceiling = ceiling as f32;
    s.average = (sum as f32 / count.max(1) as f32) / s.ceiling;
    s.mean = format!("Avg  {}", duration(sum / count.max(1))).into();
    out.ticks = (0..=4).rev().map(|i| axis(i * ceiling / 4)).collect();
    if let Some((time, name)) = peak {
        s.peak = format!("Peak  ·  {name}   {}", duration(time)).into();
    }
    let trend = |metric: Metric| {
        charts::trend(
            &points
                .iter()
                .map(|p| metric.value(&p.totals))
                .collect::<Vec<_>>(),
        )
    };
    s.spark = charts::trend(&observed).into();
    s.cpu_line = trend(Metric::Cpu).into();
    s.ram_line = trend(Metric::Memory).into();
    Ok(out)
}
