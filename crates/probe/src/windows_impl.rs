//! Windows 10/11 implementations of [`WindowProbe`] and [`ResourceProbe`].
//!
//! # Efficiency Design
//! - Checks `IsWindowVisible` first inside `EnumWindows` to skip ~90% of invisible/system HWNDs
//!   before calling any heavier DWM or process APIs.
//! - Reuses UTF-16 scratch buffers and a `(pid, creation_time) -> PathBuf` cache so steady-state
//!   1-second snapshots perform almost no heap allocations or `QueryFullProcessImageNameW` calls.
//! - Uses `sysinfo` with `ProcessRefreshKind::nothing().with_cpu().with_memory().with_exe(UpdateKind::OnlyIfNotSet)`
//!   to avoid reading command lines, environment variables, disks, or network counters.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use screentime_core::{BatteryInfo, Hwnd, ProcStats, Rect, WindowInfo};
use starship_battery::units::power::milliwatt;
use starship_battery::units::ratio::percent;
use starship_battery::{Manager as BatteryManager, State as BatteryState};
use sysinfo::{
    CpuRefreshKind, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind,
    MINIMUM_CPU_UPDATE_INTERVAL,
};
use tracing::{debug, trace, warn};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed,
    GWL_EXSTYLE, WS_EX_TOOLWINDOW,
};

use crate::frame::FrameChild;
use crate::gpu::StubGpuProbe;
use crate::traits::{GpuProbe, ProbeError, ResourceProbe, WindowProbe};

/// Maximum cached `(pid -> exe_path)` entries before pruning stale PIDs.
const MAX_EXE_CACHE_ENTRIES: usize = 512;

/// RAII guard for a Win32 `HANDLE` so handles are always closed on early return.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is a valid non-null handle acquired from `OpenProcess`
            // and owned exclusively by this guard until drop.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[derive(Debug, Clone)]
struct CachedExe {
    creation_time: u64,
    exe_path: PathBuf,
    last_seen_epoch: u64,
}

#[derive(Debug, Default)]
struct WindowProbeScratch {
    exe_cache: HashMap<u32, CachedExe>,
    path_utf16: Vec<u16>,
    epoch: u64,
}

impl WindowProbeScratch {
    fn with_buffers() -> Self {
        Self {
            exe_cache: HashMap::with_capacity(64),
            path_utf16: Vec::with_capacity(512),
            epoch: 0,
        }
    }
}

/// Windows implementation of [`WindowProbe`] using Win32 and DWM APIs.
///
/// # Mentoring Note (Interior Mutability via `Mutex`)
/// `WindowProbe::snapshot(&self)` takes `&self` rather than `&mut self`. To reuse scratch
/// buffers and our PID-to-exe cache without allocating every second, we store them inside a
/// `Mutex<WindowProbeScratch>`. Uncontended locking takes ~15 nanoseconds and also keeps
/// `WindowsWindowProbe` thread-safe (`Send + Sync`).
pub struct WindowsWindowProbe {
    scratch: Mutex<WindowProbeScratch>,
}

impl WindowsWindowProbe {
    /// Creates a new [`WindowsWindowProbe`] with pre-allocated scratch buffers.
    pub fn new() -> Self {
        Self {
            scratch: Mutex::new(WindowProbeScratch::with_buffers()),
        }
    }
}

impl Default for WindowsWindowProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowProbe for WindowsWindowProbe {
    fn snapshot(&self) -> Result<Vec<WindowInfo>, ProbeError> {
        let mut scratch = self
            .scratch
            .lock()
            .map_err(|_| ProbeError::Platform("window probe scratch mutex poisoned".to_string()))?;
        scratch.epoch = scratch.epoch.wrapping_add(1);

        let mut ctx = EnumWindowsContext {
            windows: Vec::with_capacity(32),
            scratch: &mut scratch,
            z_order_index: 0,
        };

        // SAFETY: `enum_windows_proc` expects a `*mut EnumWindowsContext` passed via `LPARAM`
        // that lives for the entire synchronous duration of `EnumWindows`.
        let enum_result = unsafe {
            EnumWindows(
                Some(enum_windows_proc),
                LPARAM((&mut ctx as *mut EnumWindowsContext) as isize),
            )
        };

        if let Err(err) = enum_result {
            return Err(ProbeError::Platform(format!("EnumWindows failed: {err}")));
        }

        // Move `windows` out of `ctx` first so `ctx`'s mutable borrow of `scratch` ends.
        let windows = ctx.windows;

        // Keep cache bounded over long multi-day runs without scanning on every tick.
        if scratch.exe_cache.len() > MAX_EXE_CACHE_ENTRIES {
            let current_epoch = scratch.epoch;
            scratch
                .exe_cache
                .retain(|_, entry| current_epoch.saturating_sub(entry.last_seen_epoch) <= 60);
        }

        Ok(windows)
    }

    fn foreground(&self) -> Result<Option<Hwnd>, ProbeError> {
        // SAFETY: `GetForegroundWindow` takes no pointers and returns null (`is_invalid`)
        // when no window currently holds foreground focus (e.g., locked screen).
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_invalid() {
            Ok(None)
        } else {
            Ok(Some(Hwnd(hwnd.0 as usize as u64)))
        }
    }

    fn tool_owner(&self, expected: Hwnd) -> Option<PathBuf> {
        // SAFETY: GetForegroundWindow takes no arguments. Use the live handle, since
        // focus may have changed while process statistics were being sampled.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_invalid() || Hwnd(hwnd.0 as usize as u64) != expected {
            return None;
        }
        // SAFETY: These APIs accept the foreground HWND and have no output pointers.
        let eligible = unsafe {
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
                && IsWindowVisible(hwnd).as_bool()
                && !IsIconic(hwnd).as_bool()
        };
        if !eligible
            || query_is_cloaked(hwnd)
            || class_matches(hwnd, b"tooltips_class32")
            || query_window_rect(hwnd, false)?.is_empty()
        {
            return None;
        }
        let mut pid = 0;
        // SAFETY: pid is writable for the synchronous call.
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 {
            return None;
        }
        let mut scratch = self.scratch.lock().ok()?;
        let (_, path) = resolve_window_process(hwnd, pid, &mut scratch)?;
        Some(path)
    }

    fn idle_time(&self) -> Result<Duration, ProbeError> {
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info.cbSize` is initialized to the exact size of `LASTINPUTINFO`.
        let ok = unsafe { GetLastInputInfo(&mut info) };
        if !ok.as_bool() {
            return Err(ProbeError::Platform("GetLastInputInfo failed".to_string()));
        }

        // SAFETY: `GetTickCount64` has no preconditions and returns monotonic ms since boot.
        let now_ms = unsafe { GetTickCount64() } as u32;
        // `LASTINPUTINFO::dwTime` is a 32-bit tick count (wraps every ~49.7 days);
        // `wrapping_sub` produces the exact elapsed ms across wraparound.
        let elapsed_ms = now_ms.wrapping_sub(info.dwTime);
        Ok(Duration::from_millis(u64::from(elapsed_ms)))
    }
}

struct EnumWindowsContext<'a> {
    windows: Vec<WindowInfo>,
    scratch: &'a mut WindowProbeScratch,
    z_order_index: usize,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` was created from `&mut EnumWindowsContext` in `snapshot()`
    // and remains valid and exclusively borrowed for the duration of `EnumWindows`.
    let ctx = unsafe { &mut *(lparam.0 as *mut EnumWindowsContext<'_>) };

    // Fast path: skip invisible windows before any heavier Win32/DWM/process calls.
    // SAFETY: `hwnd` is supplied by Windows during `EnumWindows`.
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return BOOL(1);
    }

    // Filter out tool windows (floating palettes, tray popups, etc.).
    // SAFETY: `GetWindowLongW` on a valid `HWND` is safe; returns 0 on error.
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return BOOL(1);
    }

    // Filter out tooltips using a small stack buffer (no heap allocation).
    if class_matches(hwnd, b"tooltips_class32") {
        return BOOL(1);
    }

    // SAFETY: `IsIconic` and `IsZoomed` take a valid `HWND` and return `BOOL`.
    let is_minimized = unsafe { IsIconic(hwnd) }.as_bool();
    let is_maximized = unsafe { IsZoomed(hwnd) }.as_bool();

    let Some(rect) = query_window_rect(hwnd, is_minimized) else {
        return BOOL(1);
    };
    if rect.is_empty() {
        return BOOL(1);
    }

    let is_cloaked = query_is_cloaked(hwnd);

    // Resolve owning PID and executable path (including UWP ApplicationFrameHost resolution).
    let mut host_pid: u32 = 0;
    // SAFETY: `host_pid` is a valid mutable `u32` pointer.
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut host_pid));
    }
    if host_pid == 0 {
        return BOOL(1);
    }

    let Some((pid, exe_path)) = resolve_window_process(hwnd, host_pid, ctx.scratch) else {
        return BOOL(1);
    };

    // Always-cloaked Windows system shell hosts (Start menu, Search, TextInputHost) should
    // not clutter app lists; real user apps cloaked on other virtual desktops remain tracked
    // with `is_cloaked = true` so they classify as `Hidden`.
    if is_cloaked && is_system_shell_host(&exe_path) {
        return BOOL(1);
    }

    let title = read_window_title(hwnd);
    let z_order_index = ctx.z_order_index;
    ctx.z_order_index += 1;

    ctx.windows.push(WindowInfo {
        hwnd: Hwnd(hwnd.0 as usize as u64),
        pid,
        exe_path,
        title,
        rect,
        is_minimized,
        is_cloaked,
        is_maximized,
        z_order_index,
    });

    BOOL(1)
}

fn class_matches(hwnd: HWND, expected: &[u8]) -> bool {
    let mut buf = [0u16; 64];
    // SAFETY: The binding receives a writable slice and passes its length to Win32.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    len > 0 && is_ascii_eq_ignore_case(&buf[..(len as usize).min(buf.len())], expected)
}

fn query_window_rect(hwnd: HWND, is_minimized: bool) -> Option<Rect> {
    let mut win_rect = RECT::default();
    if !is_minimized {
        // Prefer `DWMWA_EXTENDED_FRAME_BOUNDS` so Windows 10/11's invisible ~7px drop-shadow
        // borders don't skew occlusion checks.
        // SAFETY: `win_rect` matches `size_of::<RECT>()`.
        let dwm_ok = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut win_rect as *mut RECT).cast::<c_void>(),
                size_of::<RECT>() as u32,
            )
        };
        if dwm_ok.is_ok() {
            return Some(Rect {
                left: win_rect.left,
                top: win_rect.top,
                right: win_rect.right,
                bottom: win_rect.bottom,
            });
        }
    }

    // Fallback (and minimized windows): `GetWindowRect`.
    // SAFETY: `win_rect` is a valid `RECT` pointer.
    if unsafe { GetWindowRect(hwnd, &mut win_rect) }.is_err() {
        return None;
    }

    Some(Rect {
        left: win_rect.left,
        top: win_rect.top,
        right: win_rect.right,
        bottom: win_rect.bottom,
    })
}

fn query_is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    // SAFETY: `cloaked` is a `u32` matching `size_of::<u32>()`.
    let res = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
    res.is_ok() && cloaked != 0
}

fn read_window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: `buf` is a stack array of 256 `u16`s; `GetWindowTextW` truncates safely.
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        let len = (len as usize).min(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }
}

fn resolve_window_process(
    hwnd: HWND,
    host_pid: u32,
    scratch: &mut WindowProbeScratch,
) -> Option<(u32, PathBuf)> {
    let host_exe = resolve_pid_exe(host_pid, scratch)?;
    if is_file_name_eq(&host_exe, "applicationframehost.exe") {
        if let Some(child) =
            crate::frame::resolve_child(host_pid, uwp_children(hwnd, host_pid), |pid| {
                resolve_pid_exe(pid, scratch)
            })
        {
            return Some(child);
        }
        trace!(
            host_pid,
            "could not resolve child UWP process for ApplicationFrameHost.exe; keeping host exe"
        );
    }
    Some((host_pid, host_exe))
}

fn uwp_children(parent: HWND, host_pid: u32) -> Vec<FrameChild> {
    struct ChildSearch {
        host_pid: u32,
        frame: RECT,
        children: Vec<FrameChild>,
    }

    unsafe extern "system" fn child_proc(child: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to `ChildSearch` for the duration of `EnumChildWindows`.
        let search = unsafe { &mut *(lparam.0 as *mut ChildSearch) };
        let mut child_pid: u32 = 0;
        // SAFETY: `child_pid` is a valid mutable `u32` pointer.
        unsafe {
            let _ = GetWindowThreadProcessId(child, Some(&mut child_pid));
        }
        if child_pid != 0 && child_pid != search.host_pid {
            let mut rect = RECT::default();
            // SAFETY: EnumChildWindows supplies the HWND and rect is a writable stack RECT.
            let visible = unsafe {
                IsWindowVisible(child).as_bool() && GetWindowRect(child, &mut rect).is_ok()
            };
            if visible {
                let frame = search.frame;
                let width = rect
                    .right
                    .min(frame.right)
                    .saturating_sub(rect.left.max(frame.left))
                    .max(0);
                let height = rect
                    .bottom
                    .min(frame.bottom)
                    .saturating_sub(rect.top.max(frame.top))
                    .max(0);
                search.children.push(FrameChild {
                    pid: child_pid,
                    visible_area: width as u64 * height as u64,
                });
            }
        }
        BOOL(1)
    }

    // Use the same coordinate system for both sides of the intersection.
    let mut frame = RECT::default();
    // SAFETY: parent is the enumerated top-level HWND and frame is writable.
    if unsafe { GetWindowRect(parent, &mut frame) }.is_err() {
        return Vec::new();
    }
    let mut search = ChildSearch {
        host_pid,
        frame,
        children: Vec::new(),
    };

    // SAFETY: `search` lives on the stack across the synchronous `EnumChildWindows` call.
    unsafe {
        let _ = EnumChildWindows(
            Some(parent),
            Some(child_proc),
            LPARAM((&mut search as *mut ChildSearch) as isize),
        );
    }

    search.children
}

fn resolve_pid_exe(pid: u32, scratch: &mut WindowProbeScratch) -> Option<PathBuf> {
    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` requests minimal access
    // and never panics if the process exited or denies access.
    let handle = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => OwnedHandle(h),
        Err(err) => {
            trace!(pid, %err, "OpenProcess skipped");
            return None;
        }
    };

    let creation_time = query_process_creation_time(handle.0);
    if let (Some(ctime), Some(cached)) = (creation_time, scratch.exe_cache.get_mut(&pid)) {
        if cached.creation_time == ctime {
            cached.last_seen_epoch = scratch.epoch;
            return Some(cached.exe_path.clone());
        }
    }

    if scratch.path_utf16.len() < 512 {
        scratch.path_utf16.resize(512, 0);
    }

    loop {
        let mut len = scratch.path_utf16.len() as u32;
        // SAFETY: `scratch.path_utf16` is valid for `len` writable `u16` elements.
        let res = unsafe {
            QueryFullProcessImageNameW(
                handle.0,
                PROCESS_NAME_WIN32,
                PWSTR(scratch.path_utf16.as_mut_ptr()),
                &mut len,
            )
        };
        match res {
            Ok(()) => {
                let text = String::from_utf16_lossy(&scratch.path_utf16[..len as usize]);
                let path = PathBuf::from(text);
                if let Some(ctime) = creation_time {
                    scratch.exe_cache.insert(
                        pid,
                        CachedExe {
                            creation_time: ctime,
                            exe_path: path.clone(),
                            last_seen_epoch: scratch.epoch,
                        },
                    );
                }
                return Some(path);
            }
            Err(_) if scratch.path_utf16.len() < 4096 => {
                // Grow buffer once if path exceeds 512 UTF-16 code units.
                scratch.path_utf16.resize(scratch.path_utf16.len() * 2, 0);
            }
            Err(err) => {
                debug!(pid, %err, "QueryFullProcessImageNameW failed");
                return None;
            }
        }
    }
}

fn query_process_creation_time(handle: HANDLE) -> Option<u64> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: All four `FILETIME` pointers are valid writable stack locations.
    let ok = unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
    if ok.is_ok() {
        Some((u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime))
    } else {
        None
    }
}

fn is_ascii_eq_ignore_case(utf16: &[u16], ascii_lower: &[u8]) -> bool {
    utf16.len() == ascii_lower.len()
        && utf16
            .iter()
            .zip(ascii_lower.iter())
            .all(|(&w, &b)| u8::try_from(w).is_ok_and(|c| c.to_ascii_lowercase() == b))
}

fn is_file_name_eq(path: &Path, expected_lower: &str) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case(expected_lower))
}

fn is_system_shell_host(exe_path: &Path) -> bool {
    const SYSTEM_HOSTS: &[&str] = &[
        "searchhost.exe",
        "startmenuexperiencehost.exe",
        "shellexperiencehost.exe",
        "textinputhost.exe",
        "lockapp.exe",
    ];
    SYSTEM_HOSTS
        .iter()
        .any(|host| is_file_name_eq(exe_path, host))
}

/// Windows implementation of [`ResourceProbe`] backed by `sysinfo` and `starship-battery`.
pub struct WindowsResourceProbe {
    system: System,
    refresh_kind: ProcessRefreshKind,
    logical_cores: f32,
    gpu_probe: StubGpuProbe,
    battery_manager: Option<BatteryManager>,
}

impl WindowsResourceProbe {
    /// Initializes `sysinfo` with selective CPU+memory+exe refresh and warms up the first
    /// CPU baseline by performing two refreshes separated by `MINIMUM_CPU_UPDATE_INTERVAL`.
    pub fn new() -> Result<Self, ProbeError> {
        let mut system =
            System::new().map_err(|err| ProbeError::Platform(format!("sysinfo init: {err}")))?;
        system.refresh_cpu_list(CpuRefreshKind::nothing());
        let logical_cores = (system.cpus().len().max(1)) as f32;

        // Efficiency: only request CPU, memory, and exe-once-if-unset — skip env, cmd, disks, net.
        let refresh_kind = ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_exe(UpdateKind::OnlyIfNotSet);

        system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind);
        std::thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind);

        let battery_manager = match BatteryManager::new() {
            Ok(mgr) => Some(mgr),
            Err(err) => {
                warn!(%err, "failed to initialize battery manager; battery metrics unavailable");
                None
            }
        };

        Ok(Self {
            system,
            refresh_kind,
            logical_cores,
            gpu_probe: StubGpuProbe::new(),
            battery_manager,
        })
    }
}

impl ResourceProbe for WindowsResourceProbe {
    fn process_stats(&mut self) -> Result<Vec<ProcStats>, ProbeError> {
        self.system
            .refresh_processes_specifics(ProcessesToUpdate::All, true, self.refresh_kind);

        let gpu_by_pid = self.gpu_probe.sample_gpu().unwrap_or_default();
        let processes = self.system.processes();
        let mut stats = Vec::with_capacity(processes.len());

        for (&pid, process) in processes {
            let Some(exe) = process.exe() else {
                continue;
            };
            if exe.as_os_str().is_empty() {
                continue;
            }

            let pid_u32 = pid.as_u32();
            // `sysinfo` reports CPU% summed across logical cores (e.g., 400% on 4 cores),
            // so divide by `logical_cores` to normalize into `0.0..=100.0`.
            let cpu_percent = (process.cpu_usage() / self.logical_cores).clamp(0.0, 100.0);

            stats.push(ProcStats {
                pid: pid_u32,
                exe_path: exe.to_path_buf(),
                cpu_percent,
                mem_bytes: process.memory(),
                gpu_percent: gpu_by_pid.get(&pid_u32).copied(),
            });
        }

        Ok(stats)
    }

    fn battery(&self) -> Result<BatteryInfo, ProbeError> {
        let Some(manager) = &self.battery_manager else {
            return Err(ProbeError::Battery(
                "battery manager unavailable".to_string(),
            ));
        };

        let batteries = manager
            .batteries()
            .map_err(|err| ProbeError::Battery(err.to_string()))?;

        let mut count = 0u32;
        let mut pct_sum = 0.0f32;
        let mut any_charging_or_full = false;
        let mut any_discharging = false;
        let mut discharge_mw_sum = 0.0f32;

        for item in batteries {
            let Ok(bat) = item else {
                continue;
            };
            count += 1;
            pct_sum += bat.state_of_charge().get::<percent>();
            match bat.state() {
                BatteryState::Discharging => {
                    any_discharging = true;
                    discharge_mw_sum += bat.energy_rate().get::<milliwatt>().abs();
                }
                BatteryState::Charging | BatteryState::Full => {
                    any_charging_or_full = true;
                }
                _ => {}
            }
        }

        if count == 0 {
            // Desktop PC or VM without a battery: treat as plugged into AC power.
            return Ok(BatteryInfo {
                percent: 100.0,
                is_charging: true,
                discharge_rate_mw: None,
            });
        }

        let avg_pct = (pct_sum / count as f32).clamp(0.0, 100.0);
        let is_charging = !any_discharging || any_charging_or_full;
        let discharge_rate_mw = if any_discharging && discharge_mw_sum > 0.0 {
            Some(discharge_mw_sum)
        } else {
            None
        };

        Ok(BatteryInfo {
            percent: avg_pct,
            is_charging,
            discharge_rate_mw,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_window_probe_runs_without_panicking() {
        let probe = WindowsWindowProbe::new();
        let windows = probe.snapshot().unwrap();
        let _fg = probe.foreground().unwrap();
        let _idle = probe.idle_time().unwrap();

        // Every returned window must have a non-empty rect and non-empty exe path.
        for w in &windows {
            assert!(!w.rect.is_empty());
            assert!(!w.exe_path.as_os_str().is_empty());
        }
    }

    #[test]
    fn windows_resource_probe_normalizes_cpu_and_reads_battery() {
        let mut probe = WindowsResourceProbe::new().unwrap();
        let procs = probe.process_stats().unwrap();
        assert!(!procs.is_empty());
        for p in &procs {
            assert!((0.0..=100.0).contains(&p.cpu_percent));
            assert!(p.gpu_percent.is_none());
        }

        let bat = probe.battery().unwrap();
        assert!((0.0..=100.0).contains(&bat.percent));
    }
}
