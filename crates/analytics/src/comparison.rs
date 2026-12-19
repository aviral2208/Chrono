use crate::{summary::merge, Metric};
use chrono::{DateTime, TimeDelta, TimeZone, Utc};
use screentime_core::{
    usage::{Totals, UsageRow},
    CoreError, Period, WeekStart,
};
use std::ops::Range;

/// Calendar selection with an injected reference instant.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub(crate) period: Period,
    pub(crate) at: DateTime<Utc>,
    pub(crate) week: WeekStart,
}
/// Adjacent calendar ranges in Unix seconds.
#[derive(Debug, Clone)]
pub struct Ranges {
    /// Selected half-open period.
    pub current: Range<i64>,
    /// Whole preceding calendar period.
    pub previous: Range<i64>,
}
impl Window {
    /// Select a calendar period containing the reference instant.
    pub fn new(period: Period, at: DateTime<Utc>, week: WeekStart) -> Self {
        Self { period, at, week }
    }
    /// Resolve adjacent periods in the supplied local zone.
    pub fn ranges<T: TimeZone>(&self, tz: &T) -> Result<Ranges, CoreError> {
        let (start, end) = self.period.bounds_in_tz(tz, self.at, self.week)?;
        let before = start
            .checked_sub_signed(TimeDelta::seconds(1))
            .ok_or_else(|| CoreError::InvalidLocalTime(start.to_string()))?;
        let (prior, _) = self.period.bounds_in_tz(tz, before, self.week)?;
        Ok(Ranges {
            current: start.timestamp()..end.timestamp(),
            previous: prior.timestamp()..start.timestamp(),
        })
    }
}
/// Current and preceding raw observations.
#[derive(Default, Debug)]
pub struct Comparison {
    /// Selected period.
    pub current: Totals,
    /// Preceding period.
    pub previous: Totals,
}
impl Ranges {
    /// Reduce a single snapshot covering both periods.
    pub fn compare(&self, rows: &[UsageRow]) -> Comparison {
        let mut c = Comparison::default();
        for row in rows {
            if self.current.contains(&row.start) {
                merge(&mut c.current, &row.totals)
            } else if self.previous.contains(&row.start) {
                merge(&mut c.previous, &row.totals)
            }
        }
        c
    }
}
impl Comparison {
    /// Signed difference and optional percent change. Requires both measurements.
    pub fn change(&self, metric: Metric) -> Option<(f64, Option<f64>)> {
        let base = metric.value(&self.previous)?;
        let diff = metric.value(&self.current)? - base;
        Some((diff, (base != 0.).then(|| 100. * diff / base)))
    }
}
