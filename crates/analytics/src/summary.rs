use screentime_core::usage::{Totals, UsageRow};
/// A selectable dashboard metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    /// Foreground seconds, also overall screen time.
    Focused,
    /// Visible seconds.
    Visible,
    /// Hidden seconds.
    Hidden,
    /// Background seconds.
    Background,
    /// Mean CPU percentage.
    Cpu,
    /// Mean GPU percentage where available.
    Gpu,
    /// Mean resident bytes.
    Memory,
    /// Estimated energy in mWh.
    EstimatedEnergy,
}
impl Metric {
    /// Resolve a metric after all sums and counts have been combined.
    pub fn value(self, t: &Totals) -> Option<f64> {
        let mean = |v: f64, n: u64| (n != 0).then(|| v / n as f64);
        match self {
            Self::Focused => Some(t.focused_s as f64),
            Self::Visible => Some(t.visible_s as f64),
            Self::Hidden => Some(t.hidden_s as f64),
            Self::Background => Some(t.background_s as f64),
            Self::Cpu => mean(t.cpu_sum, t.cpu_n),
            Self::Memory => mean(t.mem_sum as f64, t.mem_n),
            Self::Gpu => mean(t.gpu_sum, t.gpu_n),
            Self::EstimatedEnergy => Some(t.energy_est_mwh),
        }
    }
}
pub(crate) fn merge(t: &mut Totals, r: &Totals) {
    t.focused_s = t.focused_s.saturating_add(r.focused_s);
    t.visible_s = t.visible_s.saturating_add(r.visible_s);
    t.hidden_s = t.hidden_s.saturating_add(r.hidden_s);
    t.background_s = t.background_s.saturating_add(r.background_s);
    t.cpu_sum += r.cpu_sum;
    t.cpu_n = t.cpu_n.saturating_add(r.cpu_n);
    t.gpu_sum += r.gpu_sum;
    t.gpu_n = t.gpu_n.saturating_add(r.gpu_n);
    t.mem_sum = t.mem_sum.saturating_add(r.mem_sum);
    t.mem_n = t.mem_n.saturating_add(r.mem_n);
    t.energy_est_mwh += r.energy_est_mwh;
}
/// Combine a period's rows without averaging averages.
pub fn summary(rows: &[UsageRow]) -> Totals {
    let mut t = Totals::default();
    for r in rows {
        merge(&mut t, &r.totals)
    }
    t
}
