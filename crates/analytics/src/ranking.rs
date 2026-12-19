use crate::{summary::merge, Metric};
use screentime_core::{usage::UsageRow, AppId};
use std::collections::HashMap;
/// Rank available values for a period, resolving ties by normalized identity.
pub fn rank(rows: &[UsageRow], metric: Metric, n: usize) -> Vec<(AppId, f64)> {
    let mut apps = HashMap::new();
    for r in rows {
        merge(apps.entry(&r.app_id).or_default(), &r.totals)
    }
    let mut values: Vec<_> = apps
        .into_iter()
        .filter_map(|(id, t)| metric.value(&t).map(|v| (id.clone(), v)))
        .collect();
    values.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    values.truncate(n);
    values
}
