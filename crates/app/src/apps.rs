//! Application list and on-demand detail for the selected snapshot.
use crate::{
    charts,
    generated::{AppStats, DetailStats, Sample},
    overview::{duration, Request, Snapshot},
};
use chrono::{DateTime, Local};
use screentime_analytics::{rank, summary, Metric};
use screentime_core::{display_name_from_path, AppId, Period};

use std::{collections::HashMap, path::Path};

pub(crate) fn name(id: &AppId) -> String {
    display_name_from_path(Path::new(id.as_str()))
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |c| {
                format!("{}{}", c.to_uppercase(), chars.as_str())
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}
fn cpu(v: Option<f64>) -> String {
    v.map_or_else(|| "—".into(), |n| format!("{n:.1}%"))
}
fn memory(v: Option<f64>) -> String {
    v.map_or_else(|| "—".into(), |n| format!("{:.0} MiB", n / 1048576.))
}
fn energy(v: f64) -> String {
    if v > 0. {
        format!("{:.2} Wh", v / 1000.)
    } else {
        "—".into()
    }
}

struct Entry {
    pub stats: AppStats,
    values: [Option<f64>; 4],
    search: String,
}
#[derive(Default)]
pub(crate) struct Catalog {
    entries: Vec<Entry>,
    revision: Option<u64>,
}
impl Catalog {
    pub fn list(
        &mut self,
        snapshot: &Snapshot,
        q: Request,
        query: &str,
        sort: i32,
    ) -> anyhow::Result<Vec<AppStats>> {
        if self.revision != Some(q.revision) {
            let range = q.window().ranges(&Local)?.current;
            let rows = &snapshot.rows[snapshot.rows.partition_point(|r| r.start < range.start)..];
            let total = summary(rows).focused_s;
            let values = |metric| {
                rank(rows, metric, usize::MAX)
                    .into_iter()
                    .collect::<HashMap<_, _>>()
            };
            let cpus = values(Metric::Cpu);
            let memory_values = values(Metric::Memory);
            let energies = values(Metric::EstimatedEnergy);
            self.entries = rank(rows, Metric::Focused, usize::MAX)
                .into_iter()
                .map(|(id, t)| {
                    let c = cpus.get(&id).copied();
                    let m = memory_values.get(&id).copied();
                    let e = energies.get(&id).copied().filter(|v| *v > 0.);
                    let title = name(&id);
                    let stats = AppStats {
                        initial: title.chars().take(1).collect::<String>().into(),
                        name: title.clone().into(),
                        path: id.as_str().into(),
                        time: duration(t as u64).into(),
                        cpu: cpu(c).into(),
                        ram: memory(m).into(),
                        energy: energy(e.unwrap_or_default()).into(),
                        share: if total > 0 {
                            format!("{:.1}%", t * 100. / total as f64)
                        } else {
                            "—".into()
                        }
                        .into(),
                    };
                    Entry {
                        search: format!("{title} {}", id.as_str()).to_lowercase(),
                        stats,
                        values: [Some(t), c, m, e],
                    }
                })
                .collect();
            self.revision = Some(q.revision);
        }
        let needle = query.trim().to_lowercase();
        let mut found: Vec<_> = self
            .entries
            .iter()
            .filter(|item| item.search.contains(&needle))
            .collect();
        let col = (sort.unsigned_abs() as usize).clamp(1, 4) - 1;
        found.sort_by(|a, b| match (a.values[col], b.values[col]) {
            (Some(x), Some(y)) if sort < 0 => x.total_cmp(&y),
            (Some(x), Some(y)) => y.total_cmp(&x),
            (x, y) => y.is_some().cmp(&x.is_some()),
        });
        Ok(found.into_iter().map(|entry| entry.stats.clone()).collect())
    }
}

pub(crate) fn detail(
    snapshot: &Snapshot,
    q: Request,
    path: &str,
) -> anyhow::Result<(DetailStats, Vec<Sample>)> {
    let window = q.window();
    let id = AppId::from_raw_path(path);
    let data = window.detail(&Local, &snapshot.rows, &id)?;
    let total = window
        .ranges(&Local)?
        .compare(&snapshot.rows)
        .current
        .focused_s;
    let t = data.comparison.current;
    let states = [t.focused_s, t.visible_s, t.hidden_s, t.background_s];
    let sum = states.iter().sum::<u64>().max(1);
    let fractions = states.map(|v| v as f32 / sum as f32);
    let trend = |metric: Metric| {
        charts::trend(
            &data
                .series
                .iter()
                .map(|p| metric.value(&p.totals))
                .collect::<Vec<_>>(),
        )
    };
    let samples = data
        .series
        .iter()
        .filter_map(|p| {
            let date = DateTime::from_timestamp(p.range.start, 0)?.with_timezone(&Local);
            let label = date
                .format(match crate::overview::PERIODS[q.period] {
                    Period::Hour | Period::Day => "%H:%M",
                    Period::Year => "%b %Y",
                    _ => "%d %b",
                })
                .to_string();
            Some(Sample {
                label: label.into(),
                cpu: cpu(Metric::Cpu.value(&p.totals)).into(),
                ram: memory(Metric::Memory.value(&p.totals)).into(),
            })
        })
        .collect();
    Ok((
        DetailStats {
            stats: AppStats {
                initial: name(&id).chars().take(1).collect::<String>().into(),
                name: name(&id).into(),
                path: path.into(),
                time: duration(t.focused_s).into(),
                cpu: cpu(Metric::Cpu.value(&t)).into(),
                ram: memory(Metric::Memory.value(&t)).into(),
                energy: energy(t.energy_est_mwh).into(),
                share: if total == 0 {
                    "—".to_owned()
                } else {
                    format!("{:.1}%", 100. * t.focused_s as f64 / total as f64)
                }
                .into(),
            },
            focused: duration(states[0]).into(),
            visible_time: duration(states[1]).into(),
            hidden: duration(states[2]).into(),
            background_time: duration(states[3]).into(),
            a: fractions[0],
            b: fractions[1],
            c: fractions[2],
            d: fractions[3],
            cpu_line: trend(Metric::Cpu).into(),
            ram_line: trend(Metric::Memory).into(),
        },
        samples,
    ))
}
