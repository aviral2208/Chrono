//! In-memory 1-minute usage and resource aggregation.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use screentime_core::{AppId, BatteryInfo, MinuteBucket, ProcStats, UsageState};

/// Accumulates 1-second window states and 3-second resource samples into per-app
/// [`MinuteBucket`]s, flushing completed buckets whenever a UTC minute boundary is crossed.
#[derive(Debug, Default)]
pub struct MinuteAggregator {
    current_minute_ts: Option<i64>,
    buckets: HashMap<AppId, MinuteBucket>,
    known_paths: HashMap<AppId, PathBuf>,
    // Reusable per-sample scratch map to avoid reallocating every 3 seconds.
    proc_rollup_scratch: HashMap<AppId, AppResourceObservation>,
}

#[derive(Debug, Default, Clone)]
struct AppResourceObservation {
    exe_path: PathBuf,
    cpu_sum: f64,
    mem_sum: u64,
    gpu_sum: f64,
    has_gpu: bool,
}

impl MinuteAggregator {
    /// Creates an empty [`MinuteAggregator`].
    pub fn new() -> Self {
        Self {
            current_minute_ts: None,
            buckets: HashMap::with_capacity(32),
            known_paths: HashMap::with_capacity(64),
            proc_rollup_scratch: HashMap::with_capacity(64),
        }
    }

    /// Registers a representative `exe_path` for `app_id` if not yet cached.
    pub fn remember_path(&mut self, app_id: &AppId, exe_path: &Path) {
        if !self.known_paths.contains_key(app_id) {
            self.known_paths
                .insert(app_id.clone(), exe_path.to_path_buf());
        }
    }

    /// Checks whether `now_utc` falls into a new UTC minute and, if so, drains and returns
    /// all completed buckets from the previous minute.
    pub fn advance_minute_if_needed(&mut self, now_utc: DateTime<Utc>) -> Vec<MinuteBucket> {
        let minute_ts = floor_to_minute_ts(now_utc);
        match self.current_minute_ts {
            None => {
                self.current_minute_ts = Some(minute_ts);
                Vec::new()
            }
            Some(prev) if minute_ts > prev => {
                self.current_minute_ts = Some(minute_ts);
                self.drain_buckets_sorted()
            }
            Some(_) => Vec::new(),
        }
    }

    /// Records a 1-second classified state snapshot into the active minute buckets,
    /// returning any buckets completed by crossing into a new minute.
    pub fn record_window_tick(
        &mut self,
        now_utc: DateTime<Utc>,
        states: &HashMap<AppId, UsageState>,
    ) -> Vec<MinuteBucket> {
        let finished = self.advance_minute_if_needed(now_utc);
        let minute_ts = self
            .current_minute_ts
            .unwrap_or_else(|| floor_to_minute_ts(now_utc));

        for (app_id, &state) in states {
            let bucket = self.get_or_create_bucket(app_id, minute_ts);
            match state {
                UsageState::Focused => bucket.focused_s += 1,
                UsageState::Visible => bucket.visible_s += 1,
                UsageState::Hidden => bucket.hidden_s += 1,
                UsageState::Background => bucket.background_s += 1,
            }
        }

        finished
    }

    /// Records a resource sample (typically taken every 3 seconds), accumulating sums and
    /// sample counts per [`AppId`] plus **estimated** battery drain while discharging.
    ///
    /// Multiple PIDs sharing the same [`AppId`] (e.g., browser tabs/renderers) are first
    /// summed into one application-level observation so `cpu_n` and `mem_n` count samples
    /// per app rather than per PID.
    pub fn record_resource_sample(
        &mut self,
        now_utc: DateTime<Utc>,
        procs: &[ProcStats],
        battery: Option<&BatteryInfo>,
        interval_secs: f64,
        track_background: bool,
    ) -> Vec<MinuteBucket> {
        let finished = self.advance_minute_if_needed(now_utc);
        let minute_ts = self
            .current_minute_ts
            .unwrap_or_else(|| floor_to_minute_ts(now_utc));

        self.proc_rollup_scratch.clear();
        let mut total_cpu_all_apps = 0.0f64;

        for proc_stat in procs {
            let app_id = AppId::from_exe_path(&proc_stat.exe_path);
            let cpu = f64::from(proc_stat.cpu_percent.max(0.0));
            total_cpu_all_apps += cpu;

            let entry =
                self.proc_rollup_scratch
                    .entry(app_id)
                    .or_insert_with(|| AppResourceObservation {
                        exe_path: proc_stat.exe_path.clone(),
                        cpu_sum: 0.0,
                        mem_sum: 0,
                        gpu_sum: 0.0,
                        has_gpu: false,
                    });
            entry.cpu_sum += cpu;
            entry.mem_sum = entry.mem_sum.saturating_add(proc_stat.mem_bytes);
            if let Some(gpu) = proc_stat.gpu_percent {
                entry.gpu_sum += f64::from(gpu.max(0.0));
                entry.has_gpu = true;
            }
        }

        // Battery estimate: only attribute energy while actively discharging on battery.
        // Formula (ESTIMATE):
        //   app_energy_mwh = discharge_rate_mw * (interval_secs / 3600) * (app_cpu / total_cpu)
        let discharging_interval_mwh = match battery {
            Some(bat) if !bat.is_charging => bat
                .discharge_rate_mw
                .filter(|&mw| mw > 0.0)
                .map(|mw| f64::from(mw) * (interval_secs.max(0.0) / 3600.0)),
            _ => None,
        };

        // Drain scratch entries into buckets while keeping allocated capacity on the map.
        for (app_id, obs) in self.proc_rollup_scratch.drain() {
            if !self.known_paths.contains_key(&app_id) {
                self.known_paths
                    .insert(app_id.clone(), obs.exe_path.clone());
            }

            // When background process tracking is disabled, only attach resource telemetry
            // to apps that actually had window activity in the current minute.
            if !track_background && !self.buckets.contains_key(&app_id) {
                continue;
            }

            let bucket = self
                .buckets
                .entry(app_id.clone())
                .or_insert_with(|| empty_bucket(app_id, obs.exe_path, minute_ts));

            bucket.cpu_sum += obs.cpu_sum;
            bucket.cpu_n += 1;
            bucket.mem_sum = bucket.mem_sum.saturating_add(obs.mem_sum);
            bucket.mem_n += 1;
            if obs.has_gpu {
                bucket.gpu_sum += obs.gpu_sum;
                bucket.gpu_n += 1;
            }

            if let Some(total_mwh) = discharging_interval_mwh {
                if total_cpu_all_apps > 0.0 && obs.cpu_sum > 0.0 {
                    bucket.energy_est_mwh += total_mwh * (obs.cpu_sum / total_cpu_all_apps);
                }
            }
        }

        finished
    }

    /// Drains all currently buffered buckets (used during graceful shutdown).
    pub fn drain_all(&mut self) -> Vec<MinuteBucket> {
        self.drain_buckets_sorted()
    }

    fn get_or_create_bucket(&mut self, app_id: &AppId, minute_ts: i64) -> &mut MinuteBucket {
        if !self.buckets.contains_key(app_id) {
            let exe_path = self
                .known_paths
                .get(app_id)
                .cloned()
                .unwrap_or_else(|| PathBuf::from(app_id.as_str()));
            self.buckets.insert(
                app_id.clone(),
                empty_bucket(app_id.clone(), exe_path, minute_ts),
            );
        }
        // Key was just inserted above if missing, so `entry` avoids any unwrap.
        self.buckets.entry(app_id.clone()).or_insert_with(|| {
            empty_bucket(app_id.clone(), PathBuf::from(app_id.as_str()), minute_ts)
        })
    }

    fn drain_buckets_sorted(&mut self) -> Vec<MinuteBucket> {
        let mut out: Vec<MinuteBucket> = self.buckets.drain().map(|(_, b)| b).collect();
        out.sort_by(|a, b| a.app_id.cmp(&b.app_id));
        out
    }
}

fn empty_bucket(app_id: AppId, exe_path: PathBuf, minute_ts: i64) -> MinuteBucket {
    MinuteBucket {
        app_id,
        exe_path,
        minute_ts,
        focused_s: 0,
        visible_s: 0,
        hidden_s: 0,
        background_s: 0,
        cpu_sum: 0.0,
        cpu_n: 0,
        gpu_sum: 0.0,
        gpu_n: 0,
        mem_sum: 0,
        mem_n: 0,
        energy_est_mwh: 0.0,
    }
}

/// Floors a UTC timestamp to the start of its UTC minute (`ts % 60 == 0`).
pub fn floor_to_minute_ts(dt: DateTime<Utc>) -> i64 {
    dt.timestamp().div_euclid(60) * 60
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn utc(y: i32, m: u32, d: u32, h: u32, min: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, min, s).unwrap()
    }

    #[test]
    fn minute_and_hour_boundary_rollover_flushes_completed_buckets() {
        let mut agg = MinuteAggregator::new();
        let editor = AppId::from_raw_path(r"C:\Apps\editor.exe");
        agg.remember_path(&editor, Path::new(r"C:\Apps\editor.exe"));

        let mut states = HashMap::new();
        states.insert(editor.clone(), UsageState::Focused);

        // 23:59:58 and 23:59:59 stay in minute 23:59:00
        assert!(agg
            .record_window_tick(utc(2026, 12, 31, 23, 59, 58), &states)
            .is_empty());
        assert!(agg
            .record_window_tick(utc(2026, 12, 31, 23, 59, 59), &states)
            .is_empty());

        // Crossing into 00:00:00 flushes the 23:59:00 bucket
        let flushed = agg.record_window_tick(utc(2027, 1, 1, 0, 0, 0), &states);
        assert_eq!(flushed.len(), 1);
        assert_eq!(
            flushed[0].minute_ts,
            utc(2026, 12, 31, 23, 59, 0).timestamp()
        );
        assert_eq!(flushed[0].focused_s, 2);

        // Remaining bucket on shutdown has 1 second in 00:00:00
        let remaining = agg.drain_all();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].minute_ts, utc(2027, 1, 1, 0, 0, 0).timestamp());
        assert_eq!(remaining[0].focused_s, 1);
    }

    #[test]
    fn resource_samples_sum_multi_pid_apps_and_estimate_battery_only_while_discharging() {
        let mut agg = MinuteAggregator::new();
        let t = utc(2026, 12, 14, 10, 0, 3);
        let chrome = AppId::from_raw_path(r"C:\Apps\chrome.exe");
        let editor = AppId::from_raw_path(r"C:\Apps\editor.exe");

        let mut states = HashMap::new();
        states.insert(chrome.clone(), UsageState::Focused);
        states.insert(editor.clone(), UsageState::Visible);
        agg.record_window_tick(t, &states);

        let procs = vec![
            ProcStats {
                pid: 10,
                exe_path: PathBuf::from(r"C:\Apps\chrome.exe"),
                cpu_percent: 20.0,
                mem_bytes: 300_000_000,
                gpu_percent: None,
            },
            ProcStats {
                pid: 11,
                exe_path: PathBuf::from(r"C:\Apps\chrome.exe"),
                cpu_percent: 10.0,
                mem_bytes: 200_000_000,
                gpu_percent: None,
            },
            ProcStats {
                pid: 20,
                exe_path: PathBuf::from(r"C:\Apps\editor.exe"),
                cpu_percent: 10.0,
                mem_bytes: 100_000_000,
                gpu_percent: None,
            },
        ];

        // On battery: 12,000 mW for 3 seconds = 10.0 mWh total across 40% CPU
        let discharging = BatteryInfo {
            percent: 80.0,
            is_charging: false,
            discharge_rate_mw: Some(12_000.0),
        };
        agg.record_resource_sample(t, &procs, Some(&discharging), 3.0, false);

        // On AC: should add CPU/mem sums/counts, but ZERO estimated energy
        let charging = BatteryInfo {
            percent: 80.0,
            is_charging: true,
            discharge_rate_mw: Some(12_000.0),
        };
        agg.record_resource_sample(t, &procs, Some(&charging), 3.0, false);

        let buckets = agg.drain_all();
        let chrome_b = buckets.iter().find(|b| b.app_id == chrome).unwrap();
        let editor_b = buckets.iter().find(|b| b.app_id == editor).unwrap();

        // Chrome summed 30% CPU twice -> cpu_sum = 60.0, cpu_n = 2 (avg = 30.0%)
        assert!((chrome_b.cpu_sum - 60.0).abs() < 1e-6);
        assert_eq!(chrome_b.cpu_n, 2);
        assert_eq!(chrome_b.mem_sum, 1_000_000_000);
        assert_eq!(chrome_b.mem_n, 2);
        assert!((chrome_b.energy_est_mwh - 7.5).abs() < 1e-6);

        assert!((editor_b.cpu_sum - 20.0).abs() < 1e-6);
        assert_eq!(editor_b.cpu_n, 2);
        assert!((editor_b.energy_est_mwh - 2.5).abs() < 1e-6);
    }
}
