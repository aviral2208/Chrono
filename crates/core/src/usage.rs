//! Lossless inputs shared by storage and analytics.
use crate::AppId;
/// One UTC interval for one executable.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageRow {
    /// Normalized identity.
    pub app_id: AppId,
    /// Inclusive Unix timestamp.
    pub start: i64,
    /// Available precision in seconds (60 for a minute, actual elapsed width for a rolled-up hour).
    pub seconds: u32,
    /// Additive observations.
    pub totals: Totals,
}
/// Raw sums and counts. Divide only after the final merge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Totals {
    /// Foreground seconds.
    pub focused_s: u64,
    /// Visible seconds.
    pub visible_s: u64,
    /// Hidden seconds.
    pub hidden_s: u64,
    /// Background seconds.
    pub background_s: u64,
    /// Sum of CPU percentages.
    pub cpu_sum: f64,
    /// CPU observations.
    pub cpu_n: u64,
    /// Sum of GPU percentages.
    pub gpu_sum: f64,
    /// GPU observations.
    pub gpu_n: u64,
    /// Sum of resident bytes.
    pub mem_sum: u64,
    /// Memory observations.
    pub mem_n: u64,
    /// Estimated energy in mWh.
    pub energy_est_mwh: f64,
}
