use crate::summary::merge;
use chrono::{DateTime, Days, NaiveDate, TimeZone, Utc};
use screentime_core::{
    usage::{Totals, UsageRow},
    CoreError,
};
/// Last 365 local dates through the reference date, empty for no observations.
pub fn heatmap<T: TimeZone>(
    tz: &T,
    at: DateTime<Utc>,
    rows: &[UsageRow],
) -> Result<Vec<(NaiveDate, Totals)>, CoreError> {
    let end = at.with_timezone(tz).date_naive();
    let first = end
        .checked_sub_days(Days::new(364))
        .ok_or_else(|| CoreError::InvalidLocalTime(end.to_string()))?;
    let mut out: Vec<_> = Vec::new();
    for row in rows {
        let date = DateTime::from_timestamp(row.start, 0)
            .ok_or_else(|| CoreError::InvalidLocalTime(row.start.to_string()))?
            .with_timezone(tz)
            .date_naive();
        if (first..=end).contains(&date) {
            if out.is_empty() {
                out = first
                    .iter_days()
                    .take(365)
                    .map(|d| (d, Totals::default()))
                    .collect();
            }
            merge(&mut out[(date - first).num_days() as usize].1, &row.totals)
        }
    }
    Ok(out)
}
