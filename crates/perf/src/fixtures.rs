use crate::scenarios::Scenario;
use screentime_core::{BatteryInfo, Hwnd, ProcStats, Rect, WindowInfo};
use screentime_probe::{FakeResourceProbe, FakeWindowProbe};
use std::{path::PathBuf, time::Duration};

pub(crate) fn probes(s: Scenario, generation: u64) -> (FakeWindowProbe, FakeResourceProbe) {
    let path = |i: usize| {
        PathBuf::from(format!(
            r"C:\Synthetic\set{generation}\app{}.exe",
            i % s.apps()
        ))
    };
    let windows = FakeWindowProbe::new();
    windows.set_idle_time(Duration::from_secs(if s.name == "idle" { 301 } else { 0 }));
    if s.name == "tool-focus" {
        windows.set_tool(Hwnd(99), path(0));
        windows.set_foreground(Some(Hwnd(99)));
    } else {
        windows.set_foreground(Some(Hwnd(1)));
    }
    windows.set_windows(
        (0..s.windows)
            .map(|i| {
                // Repeated rectangles produce full coverage. Disjoint ones exercise every comparison.
                let x = if s.name == "occlusion" { i } else { i % 10 } as i32 * 100;
                WindowInfo {
                    hwnd: Hwnd(i as u64 + 1),
                    pid: i as u32 + 1,
                    exe_path: path(i),
                    title: format!("Synthetic {i}"),
                    rect: Rect {
                        left: x,
                        top: 0,
                        right: x + 100,
                        bottom: 100,
                    },
                    is_minimized: s.name != "occlusion" && i % 8 == 7,
                    is_cloaked: false,
                    is_maximized: false,
                    z_order_index: i,
                }
            })
            .collect(),
    );
    let resources = FakeResourceProbe::new();
    resources.set_process_stats(
        (0..s.processes)
            .map(|i| ProcStats {
                pid: i as u32 + 1,
                exe_path: path(i),
                cpu_percent: 0.1,
                mem_bytes: 8 * 1024 * 1024,
                gpu_percent: None,
            })
            .collect(),
    );
    resources.set_battery(BatteryInfo {
        percent: 60.0,
        is_charging: false,
        discharge_rate_mw: Some(12000.0),
    });
    (windows, resources)
}

use chrono::{DateTime, Utc};
use screentime_collector::{Clock, FakeClock};
use screentime_probe::{ResourceProbe, WindowProbe};
use std::{sync::mpsc, time::Instant};

pub(crate) struct ScenarioClock<'a> {
    meter: &'a crate::counters::Meter,
    inner: FakeClock,
    scenario: Scenario,
    windows: FakeWindowProbe,
    resources: FakeResourceProbe,
}
impl<'a> ScenarioClock<'a> {
    pub fn new(
        meter: &'a crate::counters::Meter,
        scenario: Scenario,
        windows: FakeWindowProbe,
        resources: FakeResourceProbe,
    ) -> Self {
        Self {
            meter,
            inner: FakeClock::new(DateTime::UNIX_EPOCH),
            scenario,
            windows,
            resources,
        }
    }
}

impl Clock for ScenarioClock<'_> {
    fn now_utc(&self) -> DateTime<Utc> {
        self.inner.now_utc()
    }
    fn monotonic(&self) -> Instant {
        self.inner.monotonic()
    }
    fn wait_or_stop(&self, d: Duration, rx: &mpsc::Receiver<()>) -> bool {
        self.meter.end();
        let stop = self.inner.wait_or_stop(d, rx);
        if self.scenario.name == "churn" {
            let tick = self.now_utc().timestamp() as u64;
            if tick.is_multiple_of(60) {
                let (w, mut r) = probes(self.scenario, tick / 60);
                if let (Ok(windows), Ok(stats)) = (w.snapshot(), r.process_stats()) {
                    self.windows.set_windows(windows);
                    self.resources.set_process_stats(stats);
                }
            }
        }
        self.meter.begin();
        stop
    }
}
