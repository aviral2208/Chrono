//! Platform-independent probe traits and error types.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use screentime_core::{BatteryInfo, Hwnd, ProcStats, WindowInfo};
use thiserror::Error;

/// Errors returned by OS window, resource, battery, or GPU probes.
#[derive(Debug, Error)]
pub enum ProbeError {
    /// An OS API call failed unexpectedly.
    #[error("platform probe error: {0}")]
    Platform(String),

    /// Battery telemetry failed to initialize or read.
    #[error("battery probe error: {0}")]
    Battery(String),

    /// The requested probe is not implemented on the current OS target.
    #[error("probe is not supported on this platform")]
    UnsupportedPlatform,
}

/// Captures top-level window metadata, foreground state, and user idle duration.
///
/// Implementations must be safe to call every second with minimal overhead and must never
/// panic when windows or processes vanish mid-enumeration.
pub trait WindowProbe {
    /// Returns visible/tracked top-level windows ordered from frontmost (`0`) to back.
    fn snapshot(&self) -> Result<Vec<WindowInfo>, ProbeError>;

    /// Returns the currently focused foreground window handle, if any.
    fn foreground(&self) -> Result<Option<Hwnd>, ProbeError>;

    /// Returns the executable of a filtered foreground tool, if it is eligible for focus.
    fn tool_owner(&self, _hwnd: Hwnd) -> Option<PathBuf> {
        None
    }

    /// Returns how long the user has been idle (no keyboard or mouse input).
    fn idle_time(&self) -> Result<Duration, ProbeError>;
}

/// Captures per-process CPU, memory, optional GPU, and system battery metrics.
pub trait ResourceProbe {
    /// Refreshes and returns per-process resource stats for active user processes.
    fn process_stats(&mut self) -> Result<Vec<ProcStats>, ProbeError>;

    /// Reads the current system battery charge, AC state, and discharge rate.
    fn battery(&self) -> Result<BatteryInfo, ProbeError>;
}

/// Captures per-process GPU utilization percentages, keyed by PID.
pub trait GpuProbe {
    /// Samples GPU utilization (`0.0..=100.0`) per process ID.
    fn sample_gpu(&mut self) -> Result<HashMap<u32, f32>, ProbeError>;
}
