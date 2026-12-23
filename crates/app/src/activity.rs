//! Read-only calendar and day lanes. Never invent ordering inside a measured bucket.
use crate::{apps::name, generated::DateCell, overview::duration};
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, TimeZone, Utc};
use screentime_analytics::{heatmap, timeline};
use screentime_core::{usage::UsageRow, AppId, Period, WeekStart};
use screentime_storage::Reader;
use std::{
    collections::{BTreeMap, HashSet},
    fmt::Write,
};

#[derive(Default)]
pub(crate) struct Calendar {
    cells: Vec<DateCell>,
}
pub(crate) struct Activity {
    pub dates: Vec<DateCell>,
    pub lanes: Vec<Strip>,
    pub labels: Vec<String>,
    pub title: String,
    pub total: String,
    pub coarse: bool,
    pub minutes: i32,
    pub slots_by_minute: Vec<i32>,
}
pub(crate) struct Strip {
    pub app: String,
    pub time: String,
    pub paths: [String; 4],
    pub tips: Vec<String>,
}

fn bounds(date: NaiveDate) -> anyhow::Result<(DateTime<Utc>, DateTime<Utc>)> {
    let noon = date
        .and_hms_opt(12, 0, 0)
        .and_then(|v| Local.from_local_datetime(&v).earliest())
        .ok_or_else(|| anyhow::anyhow!("Invalid local date"))?;
    Ok(Period::Day.bounds_in_tz(&Local, noon.to_utc(), WeekStart::Monday)?)
}

impl Calendar {
    pub fn load(
        &mut self,
        db: &Reader,
        today: DateTime<Utc>,
        index: usize,
    ) -> anyhow::Result<Activity> {
        let end = today.with_timezone(&Local).date_naive();
        let first = end
            .checked_sub_days(Days::new(364))
            .ok_or_else(|| anyhow::anyhow!("Calendar underflow"))?;
        if self.cells.is_empty() {
            let rows = db.snapshot(bounds(first)?.0.timestamp()..bounds(end)?.1.timestamp())?;
            let seen: HashSet<_> = rows
                .iter()
                .filter_map(|r| DateTime::from_timestamp(r.start, 0))
                .map(|t| t.with_timezone(&Local).date_naive())
                .collect();
            let days = heatmap(&Local, today, &rows)?;
            let maximum = days
                .iter()
                .map(|(_, t)| t.focused_s)
                .max()
                .unwrap_or_default()
                .max(1);
            let offset = first.weekday().num_days_from_monday() as usize;
            self.cells = days
                .into_iter()
                .enumerate()
                .map(|(i, (date, t))| {
                    let has_data = seen.contains(&date);
                    let value = if has_data {
                        duration(t.focused_s)
                    } else {
                        "No data".to_owned()
                    };
                    DateCell {
                        week: ((offset + i) / 7) as i32,
                        weekday: ((offset + i) % 7) as i32,
                        month: if date.day() == 1 && i < 350 {
                            date.format("%b").to_string().into()
                        } else {
                            Default::default()
                        },
                        description: format!("{}   ·   {value}", date.format("%a %d %b %Y")).into(),
                        level: if has_data {
                            (t.focused_s * 4).div_ceil(maximum) as i32
                        } else {
                            -1
                        },
                    }
                })
                .collect();
        }
        let date = first
            .checked_add_days(Days::new(index.min(364) as u64))
            .ok_or_else(|| anyhow::anyhow!("Date out of range"))?;
        let (start, until) = bounds(date)?;
        let rows = db.snapshot(start.timestamp()..until.timestamp())?;
        let minutes = ((until - start).num_seconds() / 60) as i32;
        // At the minimum width a minute is narrower than one physical pixel.
        // Show 10-minute totals, keeping retained hourly observations whole.
        let coarse = rows.iter().any(|r| r.seconds > 60);
        // Share one hit-test map across lanes. A transition can split an
        // hour, so elapsed time alone cannot identify a retained slot.
        let mut slots_by_minute = Vec::with_capacity(minutes as usize);
        let mut slots = Vec::new();
        let mut cursor = start;
        while cursor < until {
            let next = if coarse {
                Period::Hour
                    .bounds_in_tz(&Local, cursor, WeekStart::Monday)?
                    .1
            } else {
                cursor + chrono::TimeDelta::minutes(10)
            }
            .min(until);
            let span = (next - cursor).num_minutes();
            anyhow::ensure!(span > 0, "Invalid activity interval");
            let offset = slots_by_minute.len();
            slots_by_minute.resize(offset + span as usize, slots.len() as i32);
            slots.push((offset, span as usize));
            cursor = next;
        }
        let hours = (minutes as usize).div_ceil(60);
        let mut groups: BTreeMap<&AppId, Vec<&UsageRow>> = BTreeMap::new();
        for row in timeline(&Local, start, &rows)? {
            groups.entry(&row.app_id).or_default().push(row);
        }
        let mut lanes = Vec::new();
        let mut total = 0;
        let labels: Vec<_> = (0..hours)
            .map(|i| {
                (start + chrono::TimeDelta::hours(i as i64))
                    .with_timezone(&Local)
                    .format("%H:%M")
                    .to_string()
            })
            .collect();
        for (id, group) in groups {
            let mut paths: [String; 4] = Default::default();
            let mut buckets = vec![[0u64; 4]; slots.len()];
            let mut focus = 0;
            for row in group {
                let minute = (row.start - start.timestamp()) / 60;

                let t = &row.totals;
                focus += t.focused_s;

                for (j, seconds) in [t.focused_s, t.visible_s, t.hidden_s, t.background_s]
                    .into_iter()
                    .enumerate()
                {
                    buckets[slots_by_minute[minute as usize] as usize][j] += seconds;
                }
            }
            for (slot, bucket) in buckets.iter().enumerate() {
                let (minute, span) = slots[slot];
                let mut y = 100.;
                for (j, &seconds) in bucket.iter().enumerate() {
                    if seconds == 0 {
                        continue;
                    }
                    let height = seconds as f64 * 100. / (span * 60) as f64;
                    let _ = write!(
                        paths[j],
                        "M{minute} {y:.2}v-{height:.2}h{span}v{height:.2}Z "
                    );
                    y -= height;
                }
            }
            let tips = buckets
                .into_iter()
                .enumerate()
                .map(|(slot, b)| {
                    let at = start + chrono::TimeDelta::minutes(slots[slot].0 as i64);
                    let h = at.with_timezone(&Local).format("%H:%M");
                    if b == [0; 4] {
                        format!("{h}   ·   No recorded time")
                    } else {
                        format!(
                            "{h}   ·   Focus {}   Visible {}   Hidden {}   Background {}",
                            duration(b[0]),
                            duration(b[1]),
                            duration(b[2]),
                            duration(b[3])
                        )
                    }
                })
                .collect();
            total += focus;
            lanes.push((
                focus,
                Strip {
                    app: name(id),
                    time: duration(focus),
                    paths,
                    tips,
                },
            ));
        }
        lanes.sort_by_key(|(v, _)| std::cmp::Reverse(*v));
        Ok(Activity {
            dates: self.cells.clone(),
            lanes: lanes.into_iter().map(|(_, l)| l).collect(),
            labels,
            title: date.format("%a, %d %b %Y").to_string(),
            total: if rows.is_empty() {
                "No data".into()
            } else {
                duration(total)
            },
            coarse,
            slots_by_minute,
            minutes,
        })
    }
}

pub(crate) fn present(ui: &crate::generated::OverviewWindow, day: Activity) {
    use slint::SharedString;
    ui.set_day_title(day.title.into());
    ui.set_day_total(day.total.into());
    ui.set_minutes(day.minutes);
    ui.set_coarse(day.coarse);
    crate::patch(ui.get_dates(), &day.dates, |m| ui.set_dates(m));
    let strings = |v: Vec<String>| {
        let row: Vec<SharedString> = v.into_iter().map(Into::into).collect();
        row.as_slice().into()
    };
    ui.set_slots_by_minute(day.slots_by_minute.as_slice().into());
    ui.set_hours(strings(day.labels));
    let lanes: Vec<_> = day
        .lanes
        .into_iter()
        .map(|l| crate::generated::Lane {
            app: l.app.into(),
            time: l.time.into(),
            paths: strings(l.paths.into()),
            tips: strings(l.tips),
        })
        .collect();
    ui.set_lanes(lanes.as_slice().into());
}
