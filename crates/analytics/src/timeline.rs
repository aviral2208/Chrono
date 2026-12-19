use chrono::{DateTime, TimeZone, Utc};
use screentime_core::{usage::UsageRow, CoreError, Period, WeekStart};
/// Local day ordered by instant and executable. Each row reports measured state
/// totals at its available precision. Intra-bucket ordering is unknown.
pub fn timeline<'a, T: TimeZone>(
    tz: &T,
    at: DateTime<Utc>,
    rows: &'a [UsageRow],
) -> Result<Vec<&'a UsageRow>, CoreError> {
    let (start, end) = Period::Day.bounds_in_tz(tz, at, WeekStart::Monday)?;
    let day = start.timestamp()..end.timestamp();
    let mut out: Vec<_> = rows.iter().filter(|r| day.contains(&r.start)).collect();
    out.sort_unstable_by(|a, b| a.start.cmp(&b.start).then_with(|| a.app_id.cmp(&b.app_id)));
    Ok(out)
}
