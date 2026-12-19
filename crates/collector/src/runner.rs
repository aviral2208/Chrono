//! Collector sampling loop, configuration, sink trait, and Ctrl+C shutdown helper.

use chrono::{DateTime, TimeDelta, Utc};
use screentime_core::UsageState;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;

use screentime_core::{AppId, MinuteBucket};
use screentime_probe::activity::{classify_snapshot, Activity};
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
    /// Optional bounded work after a successful active sample.
    fn active(&mut self, _now: DateTime<Utc>) {}
    /// Run calendar maintenance even on suspended or idle ticks.
    fn maintain(&mut self, _now: DateTime<Utc>) {}
    /// Finish outstanding rollups after the final committed batch.
    fn finish(&mut self) -> Result<(), CollectorError> {
        Ok(())
    }
    /// Persists a batch of completed [`MinuteBucket`]s atomically.
    fn write_minute_buckets(&mut self, buckets: &[MinuteBucket]) -> Result<(), CollectorError>;
}

/// Independent reasons to suppress observations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    /// Explicit user action.
    Manual,
    /// Workstation locked.
    Locked,
    /// Remote or local session disconnected.
    Disconnected,
    /// System suspended.
    Sleep,
}
/// A command delivered by an interruptible wait.
#[derive(Debug, Clone, Copy)]
pub enum Control {
    /// Timer elapsed or empty nonblocking poll.
    Tick,
    /// Add or remove one reason.
    Set(Reason, bool),
    /// Change windowless tracking.
    Background(bool),
    /// Request final flush and exit.
    Stop,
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
    pending: Vec<MinuteBucket>,
    held: Option<(Instant, HashMap<AppId, UsageState>)>,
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
            pending: Vec::new(),
            held: None,
            cached_running_apps: Vec::new(),
        }
    }

    /// Runs the sampling loop until a stop signal arrives on `stop_rx` (or `max_ticks` elapses),
    /// flushing all pending buckets on exit.
    pub fn run(&mut self, stop_rx: &mpsc::Receiver<()>) -> Result<(), CollectorError> {
        self.run_loop(
            |clock, duration| {
                if clock.wait_or_stop(duration, stop_rx) {
                    Control::Stop
                } else {
                    Control::Tick
                }
            },
            false,
        )
    }

    /// Wake on commands. A zero duration polls queued events before sampling.
    /// Return Stop on disconnect and Tick on timeout.
    pub fn run_controlled(
        &mut self,
        mut wait: impl FnMut(Duration) -> Control,
    ) -> Result<(), CollectorError> {
        self.run_loop(|_, duration| wait(duration), true)
    }

    fn run_loop(
        &mut self,
        mut wait: impl FnMut(&C, Duration) -> Control,
        controlled: bool,
    ) -> Result<(), CollectorError> {
        let mut command = Control::Tick;
        let mut blocked = HashSet::new();
        let mut retry_at = None;
        let mut delay = Duration::from_secs(1);
        let mut tick: u64 = 0;
        let mut frontier: Option<DateTime<Utc>> = None;
        let resource_every = self.config.resource_every_n_ticks.max(1);

        'tracking: loop {
            loop {
                match command {
                    Control::Stop => break 'tracking,
                    Control::Set(reason, true) if blocked.insert(reason) && blocked.len() == 1 => {
                        if let Some((last, states)) = self.held.take() {
                            let elapsed = self.clock.monotonic().saturating_duration_since(last);
                            let now = self.clock.now_utc();
                            if elapsed
                                <= self.config.window_interval.saturating_mul(2)
                                    + self.config.window_interval / 2
                            {
                                let start = now - TimeDelta::from_std(elapsed).unwrap_or_default();
                                self.pending.extend(self.aggregator.record_interval(
                                    start.max(frontier.unwrap_or(start)),
                                    now,
                                    &states,
                                ));
                                frontier = Some(now.max(frontier.unwrap_or(now)));
                            }
                        }
                        self.cached_running_apps.clear();
                        self.pending.extend(self.aggregator.drain_all());
                    }
                    Control::Set(reason, false) => {
                        blocked.remove(&reason);
                    }
                    Control::Background(on) => {
                        self.config.track_background = on;
                        self.cached_running_apps.clear();
                    }
                    _ => {}
                }
                if !controlled {
                    break;
                }
                command = wait(&self.clock, Duration::ZERO);
                if matches!(command, Control::Tick) {
                    break;
                }
            }
            if let Some(limit) = self.config.max_ticks {
                if tick >= limit {
                    break;
                }
            }

            let started = self.clock.monotonic();
            let mut wall = self.clock.now_utc();
            if let (Some(last), Some((instant, _))) = (frontier, &self.held) {
                let projected = last + TimeDelta::from_std(started - *instant).unwrap_or_default();
                // The two clock reads are not atomic. Keep small read jitter out of elapsed time.
                if wall >= last && (wall - projected).abs() <= TimeDelta::milliseconds(1) {
                    wall = projected;
                } else if wall < projected {
                    let closed = self.aggregator.drain_all();
                    self.pending.extend(closed);
                    if wall < last {
                        self.held = None;
                    }
                }
            }
            if blocked.is_empty() && frontier.is_none_or(|last| wall >= last) {
                self.step_once(tick, started, wall, frontier, resource_every);
                if self.held.is_some() && self.pending.is_empty() {
                    self.sink.active(wall);
                }
                frontier = Some(wall);
            }

            // Retry even on idle or failed probe ticks. The sink commits the entire slice atomically.
            if !self.pending.is_empty() && retry_at.is_none_or(|at| started >= at) {
                match self.flush_pending() {
                    Ok(()) => {
                        retry_at = None;
                        delay = Duration::from_secs(1);
                    }
                    Err(err) => {
                        warn!(%err, pending=self.pending.len(), ?delay, "write failed, retry scheduled");
                        retry_at = Some(self.clock.monotonic() + delay);
                        delay = (delay * 2).min(Duration::from_secs(60));
                    }
                }
            }
            if self.pending.is_empty() {
                self.sink.maintain(wall);
            }
            tick = tick.saturating_add(1);
            if let Some(limit) = self.config.max_ticks {
                if tick >= limit {
                    break;
                }
            }

            let now = self.clock.monotonic();
            let timeout = if blocked.is_empty() {
                self.config.window_interval.saturating_sub(now - started)
            } else {
                retry_at.map_or(Duration::from_secs(60), |at| {
                    at.saturating_duration_since(now)
                })
            };
            command = wait(&self.clock, timeout);
        }

        self.pending.extend(self.aggregator.drain_all());
        self.flush_pending().map_err(|err| {
            let count = self.pending.len();
            tracing::error!(unwritten = count, "final flush failed");
            let first = self.pending[0].minute_ts;
            let last = self.pending[count - 1].minute_ts;
            CollectorError::Sink(format!(
                "{count} unwritten app-minute rows (UTC timestamps {first}..={last}): {err}"
            ))
        })?;
        self.sink.finish()
    }

    fn step_once(
        &mut self,
        tick: u64,
        started: Instant,
        now_utc: DateTime<Utc>,
        frontier: Option<DateTime<Utc>>,
        resource_every: u64,
    ) {
        let interval = self.config.window_interval;
        let limit = interval.saturating_mul(2).saturating_add(interval / 2);
        let previous = self
            .held
            .take()
            .filter(|(last, _)| started - *last <= limit);
        // Efficiency invariant: check idle duration FIRST before enumerating windows or processes.
        let idle = match self.window_probe.idle_time() {
            Ok(d) => d,
            Err(err) => {
                warn!(%err, "idle_time probe failed; skipping tick");
                return;
            }
        };

        if idle > self.config.idle_threshold {
            debug!(idle_secs = idle.as_secs(), "user idle; skipping sampling");
            let ready = self.aggregator.reset_energy();
            self.pending.extend(ready);
            let finished = self.aggregator.advance_minute_if_needed(now_utc);
            self.pending.extend(finished);
            return;
        }

        let windows = match self.window_probe.snapshot() {
            Ok(w) => w,
            Err(err) => {
                warn!(%err, "window snapshot failed; skipping tick");
                return;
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

        if previous.is_none() {
            let ready = self.aggregator.reset_energy();
            self.pending.extend(ready);
            self.cached_running_apps.clear();
        }
        let sample_resources_this_tick = tick.is_multiple_of(resource_every)
            || (previous.is_none() && self.config.track_background);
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
                    let ready = self.aggregator.reset_energy();
                    self.pending.extend(ready);
                    self.cached_running_apps.clear();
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

        let Activity { states, tool_path } = classify_snapshot(
            &self.window_probe,
            &windows,
            foreground,
            running_slice,
            self.config.track_background,
        );
        if let Some(path) = tool_path {
            self.aggregator
                .remember_path(&AppId::from_exe_path(&path), &path);
        }
        if let Some((last, held)) = previous {
            let elapsed = TimeDelta::from_std(started - last).unwrap_or_default();
            let start = now_utc - elapsed;
            let finished = self.aggregator.record_interval(
                start.max(frontier.unwrap_or(start)),
                now_utc,
                &held,
            );
            self.pending.extend(finished);
        }
        let finished = self.aggregator.advance_minute_if_needed(now_utc);
        self.pending.extend(finished);
        self.aggregator.observe_windows(now_utc, &states);
        self.held = Some((started, states));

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
                self.config.track_background,
            );
            self.pending.extend(finished_res);
        }
    }

    fn flush_pending(&mut self) -> Result<(), CollectorError> {
        if !self.pending.is_empty() {
            self.sink.write_minute_buckets(&self.pending)?;
            self.pending.clear();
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
        active_calls: usize,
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
        fn active(&mut self, _: DateTime<Utc>) {
            self.active_calls += 1;
        }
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
        assert_eq!(all[1].focused_s, 1);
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

    struct Script<F>(FakeWindowProbe, F);
    impl<F: Fn(&FakeWindowProbe)> WindowProbe for Script<F> {
        fn idle_time(&self) -> Result<Duration, ProbeError> {
            (self.1)(&self.0);
            self.0.idle_time()
        }
        fn snapshot(&self) -> Result<Vec<WindowInfo>, ProbeError> {
            self.0.snapshot()
        }
        fn foreground(&self) -> Result<Option<Hwnd>, ProbeError> {
            self.0.foreground()
        }
    }

    fn editor() -> FakeWindowProbe {
        let w = FakeWindowProbe::new();
        w.set_windows(vec![WindowInfo {
            hwnd: Hwnd(1),
            pid: 1,
            exe_path: "editor.exe".into(),
            title: String::new(),
            rect: Rect {
                left: 0,
                top: 0,
                right: 20,
                bottom: 20,
            },
            is_minimized: false,
            is_cloaked: false,
            is_maximized: false,
            z_order_index: 0,
        }]);
        w.set_foreground(Some(Hwnd(1)));
        w
    }

    #[test]
    fn focused_palette_credits_one_executable_once_per_interval() {
        for has_window in [true, false] {
            let windows = if has_window {
                editor()
            } else {
                FakeWindowProbe::new()
            };
            windows.set_tool(Hwnd(9), "editor.exe".into());
            windows.set_foreground(Some(Hwnd(9)));
            let sink = RecordingSink::default();
            let (_tx, rx) = mpsc::channel();
            Collector::new(
                windows,
                FakeResourceProbe::new(),
                FakeClock::new(utc(2026, 1, 1, 0, 0, 0)),
                sink.clone(),
                CollectorConfig {
                    max_ticks: Some(4),
                    ..Default::default()
                },
            )
            .run(&rx)
            .unwrap();
            let rows = sink.all_buckets();
            assert_eq!(rows.len(), 1);
            let b = &rows[0];
            assert_eq!(b.app_id, AppId::from_raw_path("editor.exe"));
            assert_eq!(
                (b.focused_s, b.visible_s, b.hidden_s, b.background_s),
                (3, 0, 0, 0)
            );
        }
    }

    #[test]
    fn work_is_inside_the_tick_budget() {
        let start = utc(2026, 1, 1, 0, 0, 0);
        let clock = FakeClock::new(start);
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        let windows = Script(editor(), |_: &FakeWindowProbe| {
            clock.advance(Duration::from_millis(100))
        });
        Collector::new(
            windows,
            FakeResourceProbe::new(),
            clock.clone(),
            sink.clone(),
            CollectorConfig {
                max_ticks: Some(61),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        assert_eq!((clock.now_utc() - start).num_milliseconds(), 60100);
        assert_eq!(
            sink.all_buckets().iter().map(|b| b.focused_s).sum::<u32>(),
            60
        );
    }

    #[test]
    fn fractional_intervals_split_and_hold_previous_state() {
        let start = utc(2026, 1, 1, 0, 0, 58) + chrono::TimeDelta::milliseconds(500);
        let clock = FakeClock::new(start);
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        let windows = Script(editor(), |w: &FakeWindowProbe| {
            if clock.now_utc() > start {
                w.set_foreground(None);
            }
        });
        Collector::new(
            windows,
            FakeResourceProbe::new(),
            clock.clone(),
            sink.clone(),
            CollectorConfig {
                window_interval: Duration::from_millis(1250),
                max_ticks: Some(5),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        let rows = sink.all_buckets();
        assert_eq!(
            (rows[0].focused_s, rows[0].visible_s, rows[1].visible_s),
            (1, 0, 4)
        );
    }

    #[test]
    fn gap_limit_is_inclusive_and_longer_stalls_reset() {
        let clock = FakeClock::new(utc(2026, 1, 1, 0, 0, 0));
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        let work = std::cell::RefCell::new([2500, 2501, 1500, 0].into_iter());
        let windows = Script(editor(), |_: &FakeWindowProbe| {
            clock.advance(Duration::from_millis(work.borrow_mut().next().unwrap()))
        });
        Collector::new(
            windows,
            FakeResourceProbe::new(),
            clock.clone(),
            sink.clone(),
            CollectorConfig {
                max_ticks: Some(4),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        assert_eq!(sink.all_buckets()[0].focused_s, 4);
    }

    #[test]
    fn rewind_closes_minute_and_skips_repeated_seconds() {
        let start = utc(2026, 1, 1, 0, 1, 0);
        let clock = FakeClock::new(start);
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        let calls = std::cell::Cell::new(0);
        let windows = Script(editor(), |_: &FakeWindowProbe| {
            if calls.get() == 30 {
                clock.set(start - chrono::TimeDelta::seconds(30));
            }
            calls.set(calls.get() + 1);
        });
        Collector::new(
            windows,
            FakeResourceProbe::new(),
            clock.clone(),
            sink.clone(),
            CollectorConfig {
                max_ticks: Some(121),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        let rows = sink.all_buckets();
        assert_eq!(rows.iter().map(|b| b.focused_s).sum::<u32>(), 60);
        assert_eq!(
            rows.iter()
                .map(|b| (b.minute_ts, b.focused_s))
                .collect::<Vec<_>>(),
            vec![(start.timestamp(), 30), (start.timestamp(), 30)]
        );
    }

    #[test]
    fn wall_read_jitter_does_not_shorten_monotonic_intervals() {
        let start = utc(2026, 1, 1, 0, 0, 0);
        let clock = FakeClock::new(start);
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        let windows = Script(editor(), |_: &FakeWindowProbe| {
            if clock.now_utc() == start {
                clock.set(start - TimeDelta::microseconds(50));
            }
        });
        Collector::new(
            windows,
            FakeResourceProbe::new(),
            clock.clone(),
            sink.clone(),
            CollectorConfig {
                max_ticks: Some(3),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        assert_eq!(sink.all_buckets()[0].focused_s, 2);
    }

    #[test]
    fn immediate_stop_has_no_elapsed_credit() {
        let sink = RecordingSink::default();
        let (tx, rx) = mpsc::channel();
        tx.send(()).unwrap();
        Collector::new(
            editor(),
            FakeResourceProbe::new(),
            FakeClock::new(utc(2026, 1, 1, 0, 0, 0)),
            sink.clone(),
            CollectorConfig {
                max_ticks: Some(3),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        assert!(sink.all_buckets().is_empty());
    }

    #[test]
    fn slow_write_does_not_add_a_second_wait() {
        struct Slow(FakeClock, RecordingSink);
        impl BucketSink for Slow {
            fn write_minute_buckets(&mut self, b: &[MinuteBucket]) -> Result<(), CollectorError> {
                self.0.advance(Duration::from_millis(1500));
                self.1.write_minute_buckets(b)
            }
        }
        let start = utc(2026, 1, 1, 0, 0, 59);
        let clock = FakeClock::new(start);
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        Collector::new(
            editor(),
            FakeResourceProbe::new(),
            clock.clone(),
            Slow(clock.clone(), sink.clone()),
            CollectorConfig {
                max_ticks: Some(3),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        assert_eq!((clock.now_utc() - start).num_milliseconds(), 4000);
        assert_eq!(sink.all_buckets().len(), 2);
    }

    fn process(name: &str) -> ProcStats {
        ProcStats {
            pid: 1,
            exe_path: name.into(),
            cpu_percent: 10.0,
            mem_bytes: 100,
            gpu_percent: None,
        }
    }

    #[test]
    fn resume_refreshes_background_before_credit() {
        let clock = FakeClock::new(utc(2026, 1, 1, 0, 0, 0));
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        let res = FakeResourceProbe::new();
        res.set_process_stats(vec![process("gone.exe")]);
        let windows = Script(FakeWindowProbe::new(), |w: &FakeWindowProbe| {
            let t = clock.now_utc().timestamp() % 60;
            if t == 1 {
                res.set_process_stats(vec![process("fresh.exe")]);
            }
            w.set_idle_time(Duration::from_secs(if t == 1 { 301 } else { 300 }));
        });
        Collector::new(
            windows,
            res.clone(),
            clock.clone(),
            sink.clone(),
            CollectorConfig {
                track_background: true,
                max_ticks: Some(4),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        let rows = sink.all_buckets();
        assert_eq!(
            rows.iter()
                .find(|b| b.exe_path.ends_with("gone.exe"))
                .unwrap()
                .background_s,
            0
        );
        assert_eq!(
            rows.iter()
                .find(|b| b.exe_path.ends_with("fresh.exe"))
                .unwrap()
                .background_s,
            1
        );
    }

    #[test]
    fn failing_process_refresh_expires_background() {
        let clock = FakeClock::new(utc(2026, 1, 1, 0, 0, 0));
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        let res = FakeResourceProbe::new();
        res.set_process_stats(vec![process("gone.exe")]);
        let windows = Script(FakeWindowProbe::new(), |_: &FakeWindowProbe| {
            if clock.now_utc().timestamp() % 60 == 3 {
                res.set_error(Some("unavailable".into()));
            }
        });
        Collector::new(
            windows,
            res.clone(),
            clock.clone(),
            sink.clone(),
            CollectorConfig {
                track_background: true,
                max_ticks: Some(8),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        assert_eq!(sink.all_buckets()[0].background_s, 3);
    }

    #[test]
    fn idle_gate_counts_and_snapshot_failure_at_rollover() {
        use std::cell::Cell;
        #[derive(Default)]
        struct Counts {
            idle: Cell<u32>,
            snapshots: Cell<u32>,
            resources: Cell<u32>,
            batteries: Cell<u32>,
        }
        struct Windows<'a>(&'a Counts, FakeWindowProbe);
        impl WindowProbe for Windows<'_> {
            fn idle_time(&self) -> Result<Duration, ProbeError> {
                self.0.idle.set(self.0.idle.get() + 1);
                Ok(Duration::from_secs(if self.0.idle.get() == 1 {
                    301
                } else {
                    300
                }))
            }
            fn snapshot(&self) -> Result<Vec<WindowInfo>, ProbeError> {
                self.0.snapshots.set(self.0.snapshots.get() + 1);
                if self.0.snapshots.get() == 3 {
                    return Err(ProbeError::Platform("rollover".into()));
                }
                self.1.snapshot()
            }
            fn foreground(&self) -> Result<Option<Hwnd>, ProbeError> {
                self.1.foreground()
            }
        }
        struct Resources<'a>(&'a Counts);
        impl ResourceProbe for Resources<'_> {
            fn process_stats(&mut self) -> Result<Vec<ProcStats>, ProbeError> {
                self.0.resources.set(self.0.resources.get() + 1);
                Ok(vec![])
            }
            fn battery(&self) -> Result<BatteryInfo, ProbeError> {
                self.0.batteries.set(self.0.batteries.get() + 1);
                FakeResourceProbe::new().battery()
            }
        }
        let c = Counts::default();
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        Collector::new(
            Windows(&c, editor()),
            Resources(&c),
            FakeClock::new(utc(2026, 1, 1, 0, 0, 57)),
            sink.clone(),
            CollectorConfig {
                max_ticks: Some(6),
                resource_every_n_ticks: 1,
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        assert_eq!(
            (
                c.idle.get(),
                c.snapshots.get(),
                c.resources.get(),
                c.batteries.get()
            ),
            (6, 5, 4, 4)
        );
        assert_eq!(
            sink.all_buckets()
                .iter()
                .map(|b| b.focused_s)
                .collect::<Vec<_>>(),
            vec![1, 1]
        );
    }

    fn power(charging: bool) -> BatteryInfo {
        BatteryInfo {
            percent: 50.0,
            is_charging: charging,
            discharge_rate_mw: Some(3600.0),
        }
    }
    #[test]
    fn energy_requires_two_discharge_observations() {
        let clock = FakeClock::new(utc(2026, 1, 1, 0, 0, 0));
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        let res = FakeResourceProbe::new();
        res.set_process_stats(vec![process("editor.exe")]);
        let windows = Script(editor(), |_: &FakeWindowProbe| {
            res.set_battery(power(clock.now_utc().timestamp() % 60 == 1));
        });
        Collector::new(
            windows,
            res.clone(),
            clock.clone(),
            sink.clone(),
            CollectorConfig {
                resource_every_n_ticks: 1,
                max_ticks: Some(4),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        let row = &sink.all_buckets()[0];
        assert_eq!(row.cpu_n, 4);
        assert_eq!(row.energy_est_mwh, 1.0);
    }

    #[test]
    fn energy_splits_measured_time_without_duplicating_samples() {
        let clock = FakeClock::new(utc(2026, 1, 1, 0, 0, 59));
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        let res = FakeResourceProbe::new();
        res.set_process_stats(vec![process("editor.exe")]);
        res.set_battery(power(false));
        let windows = Script(editor(), |_: &FakeWindowProbe| {
            clock.advance(Duration::from_millis(1250))
        });
        Collector::new(
            windows,
            res,
            clock.clone(),
            sink.clone(),
            CollectorConfig {
                max_ticks: Some(4),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        let rows = sink.all_buckets();
        let totals = |ts| {
            rows.iter()
                .filter(|b| b.minute_ts == ts)
                .fold((0.0, 0, 0), |(e, c, m), b| {
                    (e + b.energy_est_mwh, c + b.cpu_n, m + b.mem_n)
                })
        };
        assert_eq!(totals(utc(2026, 1, 1, 0, 0, 0).timestamp()), (1.0, 1, 1));
        assert_eq!(totals(utc(2026, 1, 1, 0, 1, 0).timestamp()), (2.75, 1, 1));
    }

    #[test]
    fn suspend_and_missing_rate_break_discharge_baselines() {
        let clock = FakeClock::new(utc(2026, 1, 1, 0, 0, 0));
        let sink = RecordingSink::default();
        let (_tx, rx) = mpsc::channel();
        let res = FakeResourceProbe::new();
        res.set_process_stats(vec![process("editor.exe")]);
        let calls = std::cell::Cell::new(0);
        let windows = Script(editor(), |_: &FakeWindowProbe| {
            let i = calls.get();
            calls.set(i + 1);
            if i == 0 {
                clock.advance(Duration::from_secs(3600));
            }
            let mut b = power(false);
            if i == 2 {
                b.discharge_rate_mw = None;
            }
            res.set_battery(b);
        });
        Collector::new(
            windows,
            res.clone(),
            clock.clone(),
            sink.clone(),
            CollectorConfig {
                resource_every_n_ticks: 1,
                max_ticks: Some(5),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        let rows = sink.all_buckets();
        assert_eq!(
            rows.iter()
                .map(|b| (b.focused_s, b.energy_est_mwh))
                .collect::<Vec<_>>(),
            vec![(0, 0.0), (3, 1.0)]
        );
    }

    struct Flaky {
        clock: FakeClock,
        start: DateTime<Utc>,
        failures: usize,
        attempts: Arc<Mutex<Vec<i64>>>,
        saved: RecordingSink,
    }
    impl BucketSink for Flaky {
        fn write_minute_buckets(&mut self, b: &[MinuteBucket]) -> Result<(), CollectorError> {
            self.attempts
                .lock()
                .unwrap()
                .push((self.clock.now_utc() - self.start).num_seconds());
            if self.failures > 0 {
                self.failures -= 1;
                return Err(CollectorError::Sink("locked".to_string()));
            }
            self.saved.write_minute_buckets(b)
        }
    }
    #[test]
    fn transient_failures_back_off_and_preserve_all_minutes() {
        let start = utc(2026, 1, 1, 0, 0, 59);
        let clock = FakeClock::new(start);
        let attempts = Arc::new(Mutex::new(Vec::new()));
        let saved = RecordingSink::default();
        let sink = Flaky {
            clock: clock.clone(),
            start,
            failures: 7,
            attempts: attempts.clone(),
            saved: saved.clone(),
        };
        let (_tx, rx) = mpsc::channel();
        Collector::new(
            editor(),
            FakeResourceProbe::new(),
            clock,
            sink,
            CollectorConfig {
                max_ticks: Some(127),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap();
        assert_eq!(
            *attempts.lock().unwrap(),
            vec![1, 2, 4, 8, 16, 32, 64, 124, 126]
        );
        assert_eq!(
            saved
                .all_buckets()
                .iter()
                .map(|b| b.focused_s)
                .collect::<Vec<_>>(),
            vec![1, 60, 60, 5]
        );
    }

    #[test]
    fn shutdown_bypasses_backoff_and_reports_every_unwritten_row() {
        let start = utc(2026, 1, 1, 0, 0, 59);
        let clock = FakeClock::new(start);
        let attempts = Arc::new(Mutex::new(Vec::new()));
        let sink = Flaky {
            clock: clock.clone(),
            start,
            failures: 100,
            attempts: attempts.clone(),
            saved: RecordingSink::default(),
        };
        let (tx, rx) = mpsc::channel();
        let windows = Script(editor(), |_: &FakeWindowProbe| {
            if clock.now_utc() == start + TimeDelta::seconds(3) {
                tx.send(()).unwrap();
            }
        });
        let err = Collector::new(
            windows,
            FakeResourceProbe::new(),
            clock.clone(),
            sink,
            CollectorConfig {
                max_ticks: Some(10),
                ..Default::default()
            },
        )
        .run(&rx)
        .unwrap_err()
        .to_string();
        assert_eq!(*attempts.lock().unwrap(), vec![1, 2, 3]);
        assert!(
            err.contains("2 unwritten") && err.contains("locked"),
            "{err}"
        );
    }

    #[test]
    fn signal_and_disconnect_both_flush_active_minute_immediately() {
        for signal in [true, false] {
            let start = utc(2026, 1, 1, 0, 0, 0);
            let clock = FakeClock::new(start);
            let saved = RecordingSink::default();
            let (tx, rx) = mpsc::channel();
            let sender = std::cell::RefCell::new(Some(tx));
            let windows = Script(editor(), |_: &FakeWindowProbe| {
                if clock.now_utc() == start + TimeDelta::seconds(2) {
                    let tx = sender.borrow_mut().take().unwrap();
                    if signal {
                        tx.send(()).unwrap();
                        *sender.borrow_mut() = Some(tx);
                    }
                }
            });
            Collector::new(
                windows,
                FakeResourceProbe::new(),
                clock.clone(),
                saved.clone(),
                CollectorConfig {
                    max_ticks: Some(10),
                    ..Default::default()
                },
            )
            .run(&rx)
            .unwrap();
            assert_eq!(clock.now_utc(), start + TimeDelta::seconds(2));
            assert_eq!(saved.batch_count(), 1);
            assert_eq!(saved.all_buckets()[0].focused_s, 2);
        }
    }

    #[test]
    fn overlapping_suspensions_keep_fraction_and_reset_baseline() {
        use Control::*;
        use Reason::*;
        let clock = FakeClock::new(utc(2026, 1, 1, 0, 0, 0));
        let sink = RecordingSink::default();
        let mut c = Collector::new(
            editor(),
            FakeResourceProbe::new(),
            clock.clone(),
            sink.clone(),
            CollectorConfig::default(),
        );
        let mut script = [
            (1500, Set(Manual, true)),
            (1000, Set(Locked, true)),
            (1000, Set(Locked, true)),
            (1000, Set(Manual, false)),
            (1000, Set(Sleep, true)),
            (1000, Set(Sleep, false)),
            (60000, Set(Locked, false)),
            (500, Tick),
            (1000, Tick),
            (0, Stop),
        ]
        .into_iter();
        c.run_controlled(|timeout| {
            if timeout.is_zero() {
                return Tick;
            }
            let (ms, cmd) = script.next().unwrap();
            clock.advance(Duration::from_millis(ms));
            cmd
        })
        .unwrap();
        assert_eq!(
            sink.all_buckets().iter().map(|r| r.focused_s).sum::<u32>(),
            3
        );
        assert_eq!(sink.batch_count(), 2);
    }

    #[test]
    fn optional_maintenance_only_runs_after_active_samples() {
        let clock = FakeClock::new(utc(2026, 1, 1, 0, 0, 0));
        let mut c = Collector::new(
            editor(),
            FakeResourceProbe::new(),
            clock.clone(),
            RecordingSink::default(),
            CollectorConfig::default(),
        );
        let mut n = 0;
        c.run_controlled(|wait| {
            if wait.is_zero() {
                return Control::Tick;
            }
            clock.advance(wait);
            n += 1;
            match n {
                1 => Control::Set(Reason::Manual, true),
                2 => Control::Tick,
                3 => Control::Set(Reason::Manual, false),
                _ => Control::Stop,
            }
        })
        .unwrap();
        assert_eq!(c.sink.active_calls, 2);
    }
}
