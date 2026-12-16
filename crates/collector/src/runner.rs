//! Collector sampling loop, configuration, sink trait, and Ctrl+C shutdown helper.

use std::collections::HashSet;
use std::sync::mpsc;
use std::time::Duration;

use screentime_core::{classify, AppId, MinuteBucket};
use screentime_probe::{ProbeError, ResourceProbe, WindowProbe};
use thiserror::Error;
use tracing::{debug, warn};

use crate::aggregator::MinuteAggregator;
use crate::clock::Clock;

/// Errors returned by [`Collector`] setup or execution.
#[derive(Debug, Error)]
pub enum CollectorError {
    /// A platform probe failed during sampling.
    #[error("probe error: {0}")]
    Probe(#[from] ProbeError),

    /// Persisting flushed buckets to the sink failed.
    #[error("bucket sink error: {0}")]
    Sink(String),

    /// Installing the Ctrl+C signal handler failed.
    #[error("signal handler error: {0}")]
    Signal(String),
}

/// Destination for completed 1-minute buckets flushed by [`Collector`].
pub trait BucketSink {
    /// Persists a batch of completed [`MinuteBucket`]s atomically.
    fn write_minute_buckets(&mut self, buckets: &[MinuteBucket]) -> Result<(), CollectorError>;
}

/// Tuning parameters for [`Collector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollectorConfig {
    /// User inactivity duration above which sampling pauses (default: 5 minutes).
    pub idle_threshold: Duration,
    /// Window sampling interval (default: 1 second).
    pub window_interval: Duration,
    /// Refresh process CPU/memory/battery every `N` window ticks (default: 3 => 3 seconds).
    pub resource_every_n_ticks: u64,
    /// Whether to track processes with no top-level windows as `Background`.
    pub track_background: bool,
    /// Optional cap on total ticks (primarily for deterministic tests).
    pub max_ticks: Option<u64>,
}

impl Default for CollectorConfig {
    fn default() -> Self {
        Self {
            idle_threshold: Duration::from_secs(5 * 60),
            window_interval: Duration::from_secs(1),
            resource_every_n_ticks: 3,
            track_background: false,
            max_ticks: None,
        }
    }
}

/// Registers a Ctrl+C handler that notifies the returned `mpsc::Receiver<()>` immediately.
///
/// Uses a bounded `sync_channel(1)` with `try_send` so repeated Ctrl+C presses never block.
pub fn install_ctrlc_channel() -> Result<mpsc::Receiver<()>, CollectorError> {
    let (tx, rx) = mpsc::sync_channel(1);
    ctrlc::set_handler(move || {
        let _ = tx.try_send(());
    })
    .map_err(|err| CollectorError::Signal(err.to_string()))?;
    Ok(rx)
}

/// Drives the 1-second window / 3-second resource sampling loop and flushes finished
/// 1-minute buckets to a [`BucketSink`].
///
/// # Mentoring Note (Generic Parameters vs Trait Objects)
/// `Collector<W, R, C, S>` uses generic type parameters (`W: WindowProbe`, etc.) instead
/// of `Box<dyn WindowProbe>` trait objects. Rust monomorphizes generics at compile time,
/// giving zero heap allocation and zero dynamic-dispatch overhead inside the 1-second loop.
pub struct Collector<W, R, C, S> {
    window_probe: W,
    resource_probe: R,
    clock: C,
    sink: S,
    config: CollectorConfig,
    aggregator: MinuteAggregator,
    cached_running_apps: Vec<AppId>,
}

impl<W, R, C, S> Collector<W, R, C, S>
where
    W: WindowProbe,
    R: ResourceProbe,
    C: Clock,
    S: BucketSink,
{
    /// Creates a new [`Collector`] from probes, clock, sink, and configuration.
    pub fn new(
        window_probe: W,
        resource_probe: R,
        clock: C,
        sink: S,
        config: CollectorConfig,
    ) -> Self {
        Self {
            window_probe,
            resource_probe,
            clock,
            sink,
            config,
            aggregator: MinuteAggregator::new(),
            cached_running_apps: Vec::new(),
        }
    }

    /// Runs the sampling loop until a stop signal arrives on `stop_rx` (or `max_ticks` elapses),
    /// flushing all pending buckets on exit.
    pub fn run(&mut self, stop_rx: &mpsc::Receiver<()>) -> Result<(), CollectorError> {
        let mut tick: u64 = 0;
        let resource_every = self.config.resource_every_n_ticks.max(1);
        let resource_interval_secs =
            self.config.window_interval.as_secs_f64() * (resource_every as f64);

        loop {
            if let Some(limit) = self.config.max_ticks {
                if tick >= limit {
                    break;
                }
            }

            let now_utc = self.clock.now_utc();
            self.step_once(tick, now_utc, resource_every, resource_interval_secs)?;

            tick = tick.saturating_add(1);
            if let Some(limit) = self.config.max_ticks {
                if tick >= limit {
                    break;
                }
            }

            if self
                .clock
                .wait_or_stop(self.config.window_interval, stop_rx)
            {
                break;
            }
        }

        let remaining = self.aggregator.drain_all();
        self.flush_if_nonempty(&remaining)?;
        Ok(())
    }

    fn step_once(
        &mut self,
        tick: u64,
        now_utc: chrono::DateTime<chrono::Utc>,
        resource_every: u64,
        resource_interval_secs: f64,
    ) -> Result<(), CollectorError> {
        // Efficiency invariant: check idle duration FIRST before enumerating windows or processes.
        let idle = match self.window_probe.idle_time() {
            Ok(d) => d,
            Err(err) => {
                warn!(%err, "idle_time probe failed; skipping tick");
                return Ok(());
            }
        };

        if idle > self.config.idle_threshold {
            debug!(idle_secs = idle.as_secs(), "user idle; skipping sampling");
            let finished = self.aggregator.advance_minute_if_needed(now_utc);
            self.flush_if_nonempty(&finished)?;
            return Ok(());
        }

        let windows = match self.window_probe.snapshot() {
            Ok(w) => w,
            Err(err) => {
                warn!(%err, "window snapshot failed; skipping tick");
                return Ok(());
            }
        };
        let foreground = match self.window_probe.foreground() {
            Ok(fg) => fg,
            Err(err) => {
                warn!(%err, "foreground probe failed; continuing without foreground handle");
                None
            }
        };

        for w in &windows {
            let app_id = AppId::from_exe_path(&w.exe_path);
            self.aggregator.remember_path(&app_id, &w.exe_path);
        }

        let sample_resources_this_tick = tick.is_multiple_of(resource_every);
        let procs_opt = if sample_resources_this_tick {
            match self.resource_probe.process_stats() {
                Ok(procs) => {
                    if self.config.track_background {
                        update_running_apps_cache(&mut self.cached_running_apps, &procs);
                    }
                    Some(procs)
                }
                Err(err) => {
                    warn!(%err, "process_stats probe failed");
                    None
                }
            }
        } else {
            None
        };

        let running_slice = if self.config.track_background {
            self.cached_running_apps.as_slice()
        } else {
            &[]
        };

        let states = classify(
            &windows,
            foreground,
            running_slice,
            self.config.track_background,
        );
        let finished_win = self.aggregator.record_window_tick(now_utc, &states);
        self.flush_if_nonempty(&finished_win)?;

        if let Some(procs) = procs_opt {
            let battery = match self.resource_probe.battery() {
                Ok(b) => Some(b),
                Err(err) => {
                    debug!(%err, "battery probe failed; omitting battery estimate for sample");
                    None
                }
            };
            let finished_res = self.aggregator.record_resource_sample(
                now_utc,
                &procs,
                battery.as_ref(),
                resource_interval_secs,
                self.config.track_background,
            );
            self.flush_if_nonempty(&finished_res)?;
        }

        Ok(())
    }

    fn flush_if_nonempty(&mut self, buckets: &[MinuteBucket]) -> Result<(), CollectorError> {
        if !buckets.is_empty() {
            self.sink.write_minute_buckets(buckets)?;
        }
        Ok(())
    }
}

fn update_running_apps_cache(cache: &mut Vec<AppId>, procs: &[screentime_core::ProcStats]) {
    cache.clear();
    let mut seen = HashSet::with_capacity(procs.len());
    for p in procs {
        let id = AppId::from_exe_path(&p.exe_path);
        if seen.insert(id.clone()) {
            cache.push(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use chrono::{DateTime, TimeZone, Utc};
    use screentime_core::{BatteryInfo, Hwnd, ProcStats, Rect, WindowInfo};
    use screentime_probe::{FakeResourceProbe, FakeWindowProbe};

    use super::*;
    use crate::clock::FakeClock;

    #[derive(Clone, Default)]
    struct RecordingSink {
        batches: Arc<Mutex<Vec<Vec<MinuteBucket>>>>,
    }

    impl RecordingSink {
        fn all_buckets(&self) -> Vec<MinuteBucket> {
            self.batches
                .lock()
                .unwrap()
                .iter()
                .flatten()
                .cloned()
                .collect()
        }

        fn batch_count(&self) -> usize {
            self.batches.lock().unwrap().len()
        }
    }

    impl BucketSink for RecordingSink {
        fn write_minute_buckets(&mut self, buckets: &[MinuteBucket]) -> Result<(), CollectorError> {
            self.batches.lock().unwrap().push(buckets.to_vec());
            Ok(())
        }
    }

    fn utc(y: i32, m: u32, d: u32, h: u32, min: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, min, s).unwrap()
    }

    #[test]
    fn collector_buckets_across_minute_boundary_and_flushes_on_stop() {
        let win_probe = FakeWindowProbe::new();
        let res_probe = FakeResourceProbe::new();
        // Start at 10:00:57 so ticks cover :57, :58, :59 (minute 1) and :00, :01 (minute 2)
        let clock = FakeClock::new(utc(2026, 12, 14, 10, 0, 57));
        let sink = RecordingSink::default();

        win_probe.set_windows(vec![WindowInfo {
            hwnd: Hwnd(1),
            pid: 42,
            exe_path: PathBuf::from(r"C:\Apps\code.exe"),
            title: "Code".to_string(),
            rect: Rect {
                left: 0,
                top: 0,
                right: 1200,
                bottom: 800,
            },
            is_minimized: false,
            is_cloaked: false,
            is_maximized: false,
            z_order_index: 0,
        }]);
        win_probe.set_foreground(Some(Hwnd(1)));
        res_probe.set_process_stats(vec![ProcStats {
            pid: 42,
            exe_path: PathBuf::from(r"C:\Apps\code.exe"),
            cpu_percent: 15.0,
            mem_bytes: 250_000_000,
            gpu_percent: None,
        }]);
        res_probe.set_battery(BatteryInfo {
            percent: 70.0,
            is_charging: false,
            discharge_rate_mw: Some(12_000.0),
        });

        let config = CollectorConfig {
            max_ticks: Some(5),
            ..CollectorConfig::default()
        };
        let (_tx, rx) = mpsc::channel();
        let mut collector = Collector::new(win_probe, res_probe, clock, sink.clone(), config);
        collector.run(&rx).unwrap();

        // Batch 1 flushed at 10:01:00; Batch 2 flushed on loop exit (max_ticks = 5)
        assert_eq!(sink.batch_count(), 2);
        let all = sink.all_buckets();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].minute_ts, utc(2026, 12, 14, 10, 0, 0).timestamp());
        assert_eq!(all[0].focused_s, 3);
        assert_eq!(all[0].cpu_n, 1); // tick 0 sampled resources
        assert_eq!(all[1].minute_ts, utc(2026, 12, 14, 10, 1, 0).timestamp());
        assert_eq!(all[1].focused_s, 2);
        assert_eq!(all[1].cpu_n, 1); // tick 3 sampled resources
    }

    #[test]
    fn collector_skips_recording_when_idle_above_threshold_and_stops_on_signal() {
        let win_probe = FakeWindowProbe::new();
        let res_probe = FakeResourceProbe::new();
        let clock = FakeClock::new(utc(2026, 12, 14, 10, 0, 0));
        let sink = RecordingSink::default();

        win_probe.set_windows(vec![WindowInfo {
            hwnd: Hwnd(1),
            pid: 42,
            exe_path: PathBuf::from(r"C:\Apps\code.exe"),
            title: "Code".to_string(),
            rect: Rect {
                left: 0,
                top: 0,
                right: 800,
                bottom: 600,
            },
            is_minimized: false,
            is_cloaked: false,
            is_maximized: false,
            z_order_index: 0,
        }]);
        win_probe.set_foreground(Some(Hwnd(1)));
        // User has been idle for 6 minutes (> 5-minute default threshold)
        win_probe.set_idle_time(Duration::from_secs(360));

        let (tx, rx) = mpsc::channel();
        tx.send(()).unwrap(); // Stop right after first idle check & wait_or_stop

        let config = CollectorConfig {
            max_ticks: Some(10),
            ..CollectorConfig::default()
        };
        let mut collector = Collector::new(win_probe, res_probe, clock, sink.clone(), config);
        collector.run(&rx).unwrap();

        assert!(sink.all_buckets().is_empty());
    }
}
