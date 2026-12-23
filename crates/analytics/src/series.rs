use crate::{summary::merge, Window};
use chrono::{TimeDelta, TimeZone};
use screentime_core::{
    usage::{Totals, UsageRow},
    CoreError, Period,
};
use std::ops::Range;
/// One chart bucket. Range width preserves repeated hours and retained precision.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    /// Half-open UTC interval in seconds.
    pub range: Range<i64>,
    /// Combined observations.
    pub totals: Totals,
}
impl Window {
    /// Build calendar buckets, filling sparse positions only for populated periods.
    /// A pruned hour produces one coarse point.
    pub fn series<T: TimeZone>(&self, tz: &T, rows: &[UsageRow]) -> Result<Vec<Point>, CoreError> {
        let (mut cursor, end) = self.period.bounds_in_tz(tz, self.at, self.week)?;
        let selected = cursor.timestamp()..end.timestamp();
        let mut input = rows
            .iter()
            .filter(|r| selected.contains(&r.start))
            .peekable();
        if input.peek().is_none() {
            return Ok(vec![]);
        }
        let coarse = self.period == Period::Hour && input.clone().any(|r| r.seconds > 60);
        let mut out = Vec::new();
        while cursor < end {
            let next = match self.period {
                Period::Hour if coarse => end,
                Period::Hour => cursor + TimeDelta::minutes(1),
                Period::Day => Period::Hour.bounds_in_tz(tz, cursor, self.week)?.1,
                Period::Week | Period::Month => Period::Day.bounds_in_tz(tz, cursor, self.week)?.1,
                Period::Year => Period::Month.bounds_in_tz(tz, cursor, self.week)?.1,
            }
            .min(end);
            if next <= cursor {
                return Err(CoreError::InvalidLocalTime(cursor.to_string()));
            }
            out.push(Point {
                range: cursor.timestamp()..next.timestamp(),
                totals: Totals::default(),
            });
            cursor = next;
        }
        for r in input {
            let pos = out.partition_point(|p| p.range.end <= r.start);
            merge(&mut out[pos].totals, &r.totals)
        }
        Ok(out)
    }
}
