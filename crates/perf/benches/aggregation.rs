//! Pure in-memory aggregation, excluding fixture construction, probes and SQLite.
use chrono::{DateTime, TimeDelta};
use criterion::{criterion_main, BatchSize, Criterion};
use screentime_collector::MinuteAggregator;
use screentime_core::{AppId, ProcStats, UsageState};
use std::{collections::HashMap, hint::black_box};

fn bench(c: &mut Criterion) {
    let states: HashMap<_, _> = (0..20)
        .map(|i| {
            (
                AppId::from_raw_path(&format!("C:/Synthetic/app{i}.exe")),
                UsageState::Visible,
            )
        })
        .collect();
    let start = DateTime::UNIX_EPOCH;
    c.bench_function("aggregate/minute_20_apps", |b| {
        b.iter_batched(
            MinuteAggregator::new,
            |mut agg| {
                let mut t = start;
                for _ in 0..60 {
                    let next = t + TimeDelta::seconds(1);
                    black_box(agg.record_interval(t, next, black_box(&states)));
                    t = next;
                }
            },
            BatchSize::SmallInput,
        )
    });
    let procs: Vec<_> = (0..250)
        .map(|pid| ProcStats {
            pid,
            exe_path: format!("C:/Synthetic/app{}.exe", pid % 5).into(),
            cpu_percent: 0.1,
            mem_bytes: 1024,
            gpu_percent: None,
        })
        .collect();
    c.bench_function("aggregate/250_pids_5_apps", |b| {
        let mut agg = MinuteAggregator::new();
        b.iter(|| agg.record_resource_sample(start, black_box(&procs), None, true))
    });
}
fn benches() {
    bench(&mut Criterion::default().configure_from_args());
}
criterion_main!(benches);
