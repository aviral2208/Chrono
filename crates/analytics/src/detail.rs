use crate::{Comparison, Point, Window};
use chrono::TimeZone;
use screentime_core::{usage::UsageRow, AppId, CoreError};
/// Trends and period changes for a single executable.
#[derive(Debug, Default)]
pub struct Detail {
    /// Current and previous totals.
    pub comparison: Comparison,
    /// Selected period chart.
    pub series: Vec<Point>,
}
impl Window {
    /// Select a single app from a snapshot covering both periods.
    pub fn detail<T: TimeZone>(
        &self,
        tz: &T,
        rows: &[UsageRow],
        id: &AppId,
    ) -> Result<Detail, CoreError> {
        let selected: Vec<_> = rows.iter().filter(|r| &r.app_id == id).cloned().collect();
        Ok(Detail {
            comparison: self.ranges(tz)?.compare(&selected),
            series: self.series(tz, &selected)?,
        })
    }
}
