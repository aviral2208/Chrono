//! Fake probe implementations for deterministic unit and integration tests.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use screentime_core::{BatteryInfo, Hwnd, ProcStats, WindowInfo};

use crate::traits::{ProbeError, ResourceProbe, WindowProbe};

#[derive(Debug, Default)]
struct FakeWindowState {
    windows: Vec<WindowInfo>,
    foreground: Option<Hwnd>,
    tool: Option<(Hwnd, PathBuf)>,
    idle: Duration,
    error: Option<String>,
}

/// Deterministic [`WindowProbe`] backed by an in-memory state handle.
///
/// # Mentoring Note (`Arc<Mutex<T>>`)
/// `WindowProbe::snapshot(&self)` takes an immutable `&self` reference, yet tests need to
/// update windows and idle time between collector ticks while the collector owns the probe.
/// Wrapping the fake state in `Arc<Mutex<...>>` lets the test hold one clone of the handle
/// and mutate the scripted state safely across calls (or even across threads).
#[derive(Debug, Clone, Default)]
pub struct FakeWindowProbe {
    state: Arc<Mutex<FakeWindowState>>,
}

impl FakeWindowProbe {
    /// Creates a new empty [`FakeWindowProbe`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the scripted window snapshot returned by `snapshot()`.
    pub fn set_windows(&self, windows: Vec<WindowInfo>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.windows = windows;
        }
    }

    /// Sets the foreground window handle returned by `foreground()`.
    pub fn set_foreground(&self, hwnd: Option<Hwnd>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.foreground = hwnd;
        }
    }

    /// Scripts a tool HWND excluded from the regular snapshot and its owning executable.
    pub fn set_tool(&self, hwnd: Hwnd, path: PathBuf) {
        if let Ok(mut guard) = self.state.lock() {
            guard.tool = Some((hwnd, path));
        }
    }

    /// Sets the user idle duration returned by `idle_time()`.
    pub fn set_idle_time(&self, idle: Duration) {
        if let Ok(mut guard) = self.state.lock() {
            guard.idle = idle;
        }
    }

    /// Configures subsequent probe calls to return a platform error (or clears it with `None`).
    pub fn set_error(&self, message: Option<String>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.error = message;
        }
    }
}

impl WindowProbe for FakeWindowProbe {
    fn tool_owner(&self, hwnd: Hwnd) -> Option<PathBuf> {
        let state = self.state.lock().ok()?;
        let (tool, path) = state.tool.as_ref()?;
        (*tool == hwnd).then(|| path.clone())
    }

    fn snapshot(&self) -> Result<Vec<WindowInfo>, ProbeError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| ProbeError::Platform("fake window mutex poisoned".to_string()))?;
        if let Some(msg) = &guard.error {
            return Err(ProbeError::Platform(msg.clone()));
        }
        Ok(guard.windows.clone())
    }

    fn foreground(&self) -> Result<Option<Hwnd>, ProbeError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| ProbeError::Platform("fake window mutex poisoned".to_string()))?;
        if let Some(msg) = &guard.error {
            return Err(ProbeError::Platform(msg.clone()));
        }
        Ok(guard.foreground)
    }

    fn idle_time(&self) -> Result<Duration, ProbeError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| ProbeError::Platform("fake window mutex poisoned".to_string()))?;
        if let Some(msg) = &guard.error {
            return Err(ProbeError::Platform(msg.clone()));
        }
        Ok(guard.idle)
    }
}

#[derive(Debug)]
struct FakeResourceState {
    procs: Vec<ProcStats>,
    battery: BatteryInfo,
    error: Option<String>,
}

impl Default for FakeResourceState {
    fn default() -> Self {
        Self {
            procs: Vec::new(),
            battery: BatteryInfo {
                percent: 100.0,
                is_charging: true,
                discharge_rate_mw: None,
            },
            error: None,
        }
    }
}

/// Deterministic [`ResourceProbe`] backed by scripted process stats and battery info.
#[derive(Debug, Clone, Default)]
pub struct FakeResourceProbe {
    state: Arc<Mutex<FakeResourceState>>,
}

impl FakeResourceProbe {
    /// Creates a new [`FakeResourceProbe`] initialized to AC power with no processes.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the scripted process stats returned by `process_stats()`.
    pub fn set_process_stats(&self, procs: Vec<ProcStats>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.procs = procs;
        }
    }

    /// Sets the battery reading returned by `battery()`.
    pub fn set_battery(&self, battery: BatteryInfo) {
        if let Ok(mut guard) = self.state.lock() {
            guard.battery = battery;
        }
    }

    /// Configures subsequent calls to return a probe error (or clears it with `None`).
    pub fn set_error(&self, message: Option<String>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.error = message;
        }
    }
}

impl ResourceProbe for FakeResourceProbe {
    fn process_stats(&mut self) -> Result<Vec<ProcStats>, ProbeError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| ProbeError::Platform("fake resource mutex poisoned".to_string()))?;
        if let Some(msg) = &guard.error {
            return Err(ProbeError::Platform(msg.clone()));
        }
        Ok(guard.procs.clone())
    }

    fn battery(&self) -> Result<BatteryInfo, ProbeError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| ProbeError::Platform("fake resource mutex poisoned".to_string()))?;
        if let Some(msg) = &guard.error {
            return Err(ProbeError::Platform(msg.clone()));
        }
        Ok(guard.battery)
    }
}
