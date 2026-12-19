//! Repeatable collector workloads. No access to live windows or the user's database.
mod counters;
mod fixtures;
use counters::{Calls, Counted, Meter};
use screentime_probe::{ResourceProbe, WindowProbe};
use std::hint::black_box;
mod scenarios;
mod sink;
use anyhow::{ensure, Result};
use scenarios::Scenario;
use screentime_collector::{Collector, CollectorConfig};
use sink::Totals;
use std::{sync::mpsc, time::Instant};

fn run(s: Scenario, meter: &Meter, calls: &Calls) -> Result<Totals> {
    let mut totals = Totals::default();
    collect(s, meter, calls, &mut totals)?;
    ensure!(
        totals.focused == if s.name == "idle" { 0 } else { s.ticks - 1 },
        "incorrect focused time {totals:?}"
    );
    Ok(totals)
}
fn collect(
    s: Scenario,
    meter: &Meter,
    calls: &Calls,
    sink: impl screentime_collector::BucketSink,
) -> Result<()> {
    let (windows, resources) = fixtures::probes(s, 0);
    let clock = fixtures::ScenarioClock::new(meter, s, windows.clone(), resources.clone());
    let (_tx, rx) = mpsc::channel();

    let mut collector = Collector::new(
        Counted(windows, calls),
        Counted(resources, calls),
        clock,
        sink,
        CollectorConfig {
            max_ticks: Some(s.ticks),
            track_background: s.background(),
            ..Default::default()
        },
    );
    meter.begin();
    let result = collector.run(&rx);
    meter.end();
    result?;
    let active = if s.name == "idle" { 0 } else { s.ticks };
    ensure!(
        calls.idle.get() == s.ticks
            && calls.snapshot.get() == active
            && calls.foreground.get() == active
            && calls.tool_owner.get() == if s.name == "tool-focus" { active } else { 0 }
            && calls.process.get() == active.div_ceil(3)
            && calls.battery.get() == active.div_ceil(3),
        "unexpected probe calls {calls:?}"
    );
    Ok(())
}

// Replay the fake probe calls alone to quantify the fixture's clone costs.
fn replay(s: Scenario, meter: &Meter) -> Result<()> {
    let (w, mut r) = fixtures::probes(s, 0);
    for i in 0..s.ticks {
        if s.name == "churn" && i > 0 && i % 60 == 0 {
            let (new_w, mut new_r) = fixtures::probes(s, i / 60);
            w.set_windows(new_w.snapshot()?);
            r.set_process_stats(new_r.process_stats()?);
        }
        meter.begin();
        if w.idle_time()?.as_secs() <= 300 {
            let windows = w.snapshot()?;
            if let Some(fg) = black_box(w.foreground()?) {
                if s.name == "tool-focus" {
                    black_box(w.tool_owner(fg));
                }
            }
            if i % 3 == 0 {
                black_box(r.process_stats()?);
                black_box(r.battery()?);
            }
            black_box(windows);
        }
        meter.end();
    }
    Ok(())
}

fn main() -> Result<()> {
    for s in scenarios::select(&std::env::args().skip(1).collect::<Vec<_>>())? {
        let timing = Meter::new(false, s.ticks);
        let calls = Calls::default();
        let begin = Instant::now();
        let totals = run(s, &timing, &calls)?;
        let elapsed = begin.elapsed();
        let memory = Meter::new(true, s.ticks);
        ensure!(
            totals == run(s, &memory, &Calls::default())?,
            "inconsistent passes"
        );
        let fixture = Meter::new(false, s.ticks);
        let clones = Meter::new(true, s.ticks);
        replay(s, &fixture)?;
        replay(s, &clones)?;
        let n = s.ticks as f64;
        let a = memory.allocations();
        let f = clones.allocations();
        println!(
            concat!(
                "{} ticks={} elapsed_ms={:.3} tick_us={:.3?} alloc/tick={:.2} ",
                "bytes/tick={:.2} net_B={} fixture_us={:.3} fixture_alloc/tick={:.2} ",
                "fixture_B/tick={:.2} calls={}/{}/{}/{}/{} tool_lookups={} {:?}"
            ),
            s.name,
            s.ticks,
            elapsed.as_secs_f64() * 1000.0,
            timing.latency(),
            a.count as f64 / n,
            a.bytes as f64 / n,
            a.net,
            fixture.latency()[0],
            f.count as f64 / n,
            f.bytes as f64 / n,
            calls.idle.get(),
            calls.snapshot.get(),
            calls.foreground.get(),
            calls.process.get(),
            calls.battery.get(),
            calls.tool_owner.get(),
            totals
        );
        if matches!(s.name, "long-running" | "storage-heavy") {
            sink::measure_storage(s, &totals)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeatable_workloads() {
        for mut s in scenarios::all() {
            s.ticks = 62;
            let totals = run(s, &Meter::new(false, s.ticks), &Calls::default()).unwrap();
            assert_eq!(
                totals,
                run(s, &Meter::new(false, s.ticks), &Calls::default()).unwrap()
            );
            if s.name == "idle" {
                assert_eq!(totals, Totals::default());
            } else {
                assert_eq!(totals.focused, 61);
                assert_eq!(totals.writes, 2);
            }
        }
    }
}
