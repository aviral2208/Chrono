//! `screentime-cli live` subcommand: real-time 1-second terminal view.

use std::collections::{HashMap, HashSet};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Local;
use comfy_table::{presets::UTF8_FULL, Cell, CellAlignment, ContentArrangement, Table};
use crossterm::cursor::{Hide, MoveTo, Show};
use crossterm::terminal::{Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{execute, queue};
use screentime_collector::install_ctrlc_channel;
use screentime_core::{display_name_from_path, AppId, BatteryInfo, ProcStats, UsageState};
use screentime_probe::{ResourceProbe, WindowProbe};

#[cfg(windows)]
use screentime_probe::{
    activity::{classify_snapshot, Activity},
    WindowsResourceProbe, WindowsWindowProbe,
};

struct AlternateScreenGuard;

impl AlternateScreenGuard {
    fn enter() -> Result<Self> {
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen, Hide)?;
        Ok(Self)
    }
}

impl Drop for AlternateScreenGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        let _ = execute!(stdout, Show, LeaveAlternateScreen);
    }
}

#[derive(Debug, Default)]
struct LiveAppRow {
    display_name: String,
    state: Option<UsageState>,
    cpu_percent: f32,
    mem_bytes: u64,
    pid_count: usize,
}

/// Runs the live 1-second terminal dashboard until Ctrl+C.
pub fn run_live(track_background: bool, top: Option<usize>) -> Result<()> {
    #[cfg(not(windows))]
    {
        let _ = (track_background, top);
        anyhow::bail!("`screentime-cli live` currently supports Windows only");
    }

    #[cfg(windows)]
    {
        let win_probe = WindowsWindowProbe::new();
        let mut res_probe = WindowsResourceProbe::new()?;
        let stop_rx = install_ctrlc_channel()?;
        let _screen_guard = AlternateScreenGuard::enter()?;

        let mut cached_procs: Vec<ProcStats> = Vec::new();
        let mut cached_running_apps: Vec<AppId> = Vec::new();
        let mut cached_battery: Option<BatteryInfo> = None;
        let mut tick: u64 = 0;

        loop {
            let tick_start = Instant::now();

            let idle = win_probe.idle_time().unwrap_or(Duration::ZERO);
            let windows = win_probe.snapshot()?;
            let foreground = win_probe.foreground()?;

            if tick.is_multiple_of(3) {
                cached_procs = res_probe.process_stats()?;
                cached_battery = res_probe.battery().ok();
                if track_background {
                    refresh_running_apps(&mut cached_running_apps, &cached_procs);
                }
            }

            let running_slice = if track_background {
                cached_running_apps.as_slice()
            } else {
                &[]
            };
            let activity = classify_snapshot(
                &win_probe,
                &windows,
                foreground,
                running_slice,
                track_background,
            );
            let rows = build_live_rows(&windows, activity, &cached_procs, top);
            let frame = render_live_frame(&rows, idle, cached_battery.as_ref(), track_background);

            let mut stdout = io::stdout().lock();
            queue!(stdout, MoveTo(0, 0), Clear(ClearType::FromCursorDown))?;
            stdout.write_all(frame.as_bytes())?;
            stdout.flush()?;

            tick = tick.wrapping_add(1);
            let elapsed = tick_start.elapsed();
            let sleep_dur = Duration::from_secs(1).saturating_sub(elapsed);
            match stop_rx.recv_timeout(sleep_dur) {
                Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }

        Ok(())
    }
}

#[cfg(windows)]
fn refresh_running_apps(out: &mut Vec<AppId>, procs: &[ProcStats]) {
    out.clear();
    let mut seen = HashSet::with_capacity(procs.len());
    for p in procs {
        let id = AppId::from_exe_path(&p.exe_path);
        if seen.insert(id.clone()) {
            out.push(id);
        }
    }
}

#[cfg(windows)]
fn build_live_rows(
    windows: &[screentime_core::WindowInfo],
    activity: Activity,
    procs: &[ProcStats],
    top: Option<usize>,
) -> Vec<LiveAppRow> {
    let Activity { states, tool_path } = activity;
    let mut paths: HashMap<AppId, PathBuf> = HashMap::with_capacity(states.len());
    if let Some(path) = tool_path {
        paths.insert(AppId::from_exe_path(&path), path);
    }
    for w in windows {
        let id = AppId::from_exe_path(&w.exe_path);
        paths.entry(id).or_insert_with(|| w.exe_path.clone());
    }
    for p in procs {
        let id = AppId::from_exe_path(&p.exe_path);
        paths.entry(id).or_insert_with(|| p.exe_path.clone());
    }

    let mut rows: HashMap<AppId, LiveAppRow> = HashMap::with_capacity(states.len());
    for (app_id, &state) in &states {
        let name = paths
            .get(app_id)
            .map(|p| display_name_from_path(p))
            .unwrap_or_else(|| app_id.as_str().to_string());
        rows.insert(
            app_id.clone(),
            LiveAppRow {
                display_name: name,
                state: Some(state),
                cpu_percent: 0.0,
                mem_bytes: 0,
                pid_count: 0,
            },
        );
    }

    for proc_stat in procs {
        let app_id = AppId::from_exe_path(&proc_stat.exe_path);
        if let Some(row) = rows.get_mut(&app_id) {
            row.cpu_percent += proc_stat.cpu_percent;
            row.mem_bytes = row.mem_bytes.saturating_add(proc_stat.mem_bytes);
            row.pid_count += 1;
        }
    }

    let mut list: Vec<LiveAppRow> = rows.into_values().collect();
    list.sort_by(|a, b| {
        b.state
            .cmp(&a.state)
            .then_with(|| b.cpu_percent.total_cmp(&a.cpu_percent))
            .then_with(|| a.display_name.cmp(&b.display_name))
    });
    if let Some(limit) = top {
        list.truncate(limit);
    }
    list
}

#[cfg(windows)]
fn render_live_frame(
    rows: &[LiveAppRow],
    idle: Duration,
    battery: Option<&BatteryInfo>,
    track_background: bool,
) -> String {
    let now_str = Local::now().format("%H:%M:%S");
    let battery_str = match battery {
        Some(b) if b.is_charging => format!("AC ({:.0}%)", b.percent),
        Some(b) => match b.discharge_rate_mw {
            Some(mw) => format!("Battery {:.0}% (~{:.1} W)", b.percent, mw / 1000.0),
            None => format!("Battery {:.0}%", b.percent),
        },
        None => "Battery N/A".to_string(),
    };

    let mut table = Table::new();
    table
        .load_style(UTF8_FULL)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec!["App", "State", "CPU %", "Memory", "PIDs"]);

    for row in rows {
        let state_label = match row.state {
            Some(UsageState::Focused) => "Focused",
            Some(UsageState::Visible) => "Visible",
            Some(UsageState::Hidden) => "Hidden",
            Some(UsageState::Background) => "Background",
            None => "-",
        };
        let mem_mb = (row.mem_bytes as f64) / (1024.0 * 1024.0);
        table.add_row(vec![
            Cell::new(&row.display_name),
            Cell::new(state_label),
            Cell::new(format!("{:.1}%", row.cpu_percent)).set_alignment(CellAlignment::Right),
            Cell::new(format!("{mem_mb:.1} MB")).set_alignment(CellAlignment::Right),
            Cell::new(row.pid_count).set_alignment(CellAlignment::Right),
        ]);
    }

    format!(
        "screentime live | {now_str} | idle: {}s | {battery_str} | bg: {} | Ctrl+C to quit\n{table}\n",
        idle.as_secs(),
        if track_background { "on" } else { "off" }
    )
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use screentime_core::Hwnd;
    use screentime_probe::FakeWindowProbe;
    #[test]
    fn focused_tool_only_row_has_app_name_before_first_process_refresh() {
        let w = FakeWindowProbe::new();
        w.set_foreground(Some(Hwnd(12)));
        w.set_tool(Hwnd(12), r"C:\Apps\MyEditor.exe".into());
        let activity = classify_snapshot(&w, &[], w.foreground().unwrap(), &[], false);
        let rows = build_live_rows(&[], activity, &[], Some(1));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].display_name, "MyEditor");
        assert_eq!(rows[0].state, Some(UsageState::Focused));
    }
}
