//! Core domain types shared across all `screentime` crates.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use thiserror::Error;

/// Errors produced by pure domain calculations in `screentime-core`.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// A local calendar date/time could not be mapped to a valid UTC timestamp.
    #[error("could not resolve local datetime `{0}` to a valid timestamp")]
    InvalidLocalTime(String),
}

/// Stable identifier for an application, derived from its normalized executable path.
///
/// Multiple PIDs from the same executable (such as Chrome's browser, GPU, and renderer
/// processes) share one `AppId` so time and resource usage roll up per application.
///
/// # Mentoring Note (`Arc<str>`)
/// Instead of wrapping a `String` (which allocates a new heap buffer on every `.clone()`)
/// or using `&'a str` (which would force lifetime annotations `'a` onto every struct that
/// stores an `AppId`), we wrap `Arc<str>` — an atomically reference-counted string slice.
/// `AppId` is still an owned, thread-safe type with no lifetimes, and cloning it in the
/// 1-second sampling loop just increments an integer counter.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AppId(Arc<str>);

impl AppId {
    /// Creates an [`AppId`] from an executable path, normalizing platform path quirks.
    ///
    /// On Windows, paths are case-insensitive and may begin with the `\\?\` extended-length
    /// prefix, so we strip `\\?\`, convert `/` to `\`, and lowercase the path so all PIDs
    /// for an executable map to the exact same `AppId`.
    pub fn from_exe_path(path: &Path) -> Self {
        let raw = path.to_string_lossy();
        Self::from_raw_path(&raw)
    }

    /// Creates an [`AppId`] directly from a pre-normalized string identifier (useful in tests
    /// or when loading an already-normalized path from SQLite).
    pub fn from_raw_path(raw: &str) -> Self {
        let normalized = normalize_exe_path(raw);
        Self(Arc::from(normalized))
    }

    /// Returns the normalized executable path string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn normalize_exe_path(raw: &str) -> String {
    #[cfg(windows)]
    {
        let trimmed = raw.strip_prefix(r"\\?\").unwrap_or(raw);
        let mut out = String::with_capacity(trimmed.len());
        for ch in trimmed.chars() {
            if ch == '/' {
                out.push('\\');
            } else {
                for lc in ch.to_lowercase() {
                    out.push(lc);
                }
            }
        }
        out
    }
    #[cfg(not(windows))]
    {
        raw.to_string()
    }
}

/// Extracts a human-friendly short display name from an executable path
/// (e.g., `C:\Program Files\Google\Chrome\Application\chrome.exe` -> `"chrome"`).
pub fn display_name_from_path(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// OS-agnostic wrapper for a native window handle (`HWND` on Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hwnd(pub u64);

/// Axis-aligned screen rectangle in virtual screen coordinates (`left < right`, `top < bottom`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    /// Left edge X coordinate.
    pub left: i32,
    /// Top edge Y coordinate.
    pub top: i32,
    /// Right edge X coordinate (exclusive in Win32 `RECT`).
    pub right: i32,
    /// Bottom edge Y coordinate (exclusive in Win32 `RECT`).
    pub bottom: i32,
}

impl Rect {
    /// Returns the horizontal width of the rectangle (clamped to `0` if inverted).
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    /// Returns the vertical height of the rectangle (clamped to `0` if inverted).
    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    /// Returns `true` if the rectangle has zero or negative area.
    pub fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    /// Returns `true` if `self` completely covers `other` (and neither rectangle is empty).
    pub fn contains(&self, other: &Rect) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }
}

/// Activity state of an application during a 1-second observation.
///
/// # Mentoring Note (Enum Variant Ordering)
/// Because variants are declared from lowest to highest activity (`Background < Hidden <
/// Visible < Focused`), `#[derive(PartialOrd, Ord)]` lets us merge multiple windows of the
/// same app with a simple `existing.max(candidate)` comparison — no manual `match` table needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UsageState {
    /// Process is running with no top-level window.
    Background,
    /// App has at least one window, but all of them are minimized, cloaked, or covered.
    Hidden,
    /// App has at least one non-minimized, non-cloaked, uncovered window that is not focused.
    Visible,
    /// App owns the current foreground window.
    Focused,
}

/// Snapshot of a single top-level window at one point in time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    /// Native window handle wrapper.
    pub hwnd: Hwnd,
    /// Owning process ID (resolved past `ApplicationFrameHost.exe` when feasible).
    pub pid: u32,
    /// Full path to the owning executable.
    pub exe_path: PathBuf,
    /// Window title text (may be empty).
    pub title: String,
    /// Screen bounding rectangle.
    pub rect: Rect,
    /// Whether the window is minimized (`IsIconic`).
    pub is_minimized: bool,
    /// Whether the window is cloaked by DWM (e.g., on another virtual desktop).
    pub is_cloaked: bool,
    /// Whether the window is maximized (`IsZoomed`).
    pub is_maximized: bool,
    /// Z-order index where `0` is the topmost window and larger indices sit behind it.
    pub z_order_index: usize,
}

/// Resource usage snapshot for a single OS process.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcStats {
    /// Process ID.
    pub pid: u32,
    /// Full path to the process executable (used to group processes into an [`AppId`]).
    pub exe_path: PathBuf,
    /// Logical-core-normalized CPU utilization percentage (`0.0..=100.0`).
    pub cpu_percent: f32,
    /// Resident memory usage in bytes.
    pub mem_bytes: u64,
    /// Optional GPU utilization percentage (populated once a `GpuProbe` implementation exists).
    pub gpu_percent: Option<f32>,
}

/// System battery state at one point in time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatteryInfo {
    /// Remaining battery charge percentage (`0.0..=100.0`).
    pub percent: f32,
    /// `true` when plugged into AC power / charging (or desktop with no battery).
    pub is_charging: bool,
    /// Current discharge rate in milliwatts while on battery, if reported by the OS.
    pub discharge_rate_mw: Option<f32>,
}

/// One 1-second observation mapping each active application to its classified [`UsageState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    /// UTC timestamp when the sample was taken.
    pub timestamp_utc: DateTime<Utc>,
    /// Classified state per observed application.
    pub states: HashMap<AppId, UsageState>,
}

/// Aggregated 1-minute usage and resource telemetry for a single application.
///
/// Stores raw sums and sample counts (`cpu_sum`/`cpu_n`, etc.) rather than precomputed
/// averages so multi-minute, hour, day, week, month, and year rollups remain exact.
#[derive(Debug, Clone, PartialEq)]
pub struct MinuteBucket {
    /// Normalized application identifier.
    pub app_id: AppId,
    /// Representative executable path for inserting/updating the `apps` table.
    pub exe_path: PathBuf,
    /// UTC Unix timestamp in seconds rounded down to the start of the minute (`ts % 60 == 0`).
    pub minute_ts: i64,
    /// Seconds spent in [`UsageState::Focused`] during this minute.
    pub focused_s: u32,
    /// Seconds spent in [`UsageState::Visible`] during this minute.
    pub visible_s: u32,
    /// Seconds spent in [`UsageState::Hidden`] during this minute.
    pub hidden_s: u32,
    /// Seconds spent in [`UsageState::Background`] during this minute.
    pub background_s: u32,
    /// Sum of CPU% samples recorded for this app during this minute.
    pub cpu_sum: f64,
    /// Number of CPU% samples recorded for this app during this minute.
    pub cpu_n: u32,
    /// Sum of GPU% samples recorded for this app during this minute.
    pub gpu_sum: f64,
    /// Number of GPU% samples recorded for this app during this minute.
    pub gpu_n: u32,
    /// Sum of resident memory (bytes) samples recorded for this app during this minute.
    pub mem_sum: u64,
    /// Number of memory samples recorded for this app during this minute.
    pub mem_n: u32,
    /// **Estimated** battery energy consumed by this app in milliwatt-hours (`mWh`).
    pub energy_est_mwh: f64,
}
