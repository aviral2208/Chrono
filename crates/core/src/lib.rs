//! Pure domain types, window classification, and local-time period math for `screentime`.
//!
//! This crate intentionally performs **no I/O and no OS calls**, making all logic
//! deterministic, fast, and straightforward to unit-test.

pub mod classify;
pub mod model;
pub mod period;
pub mod usage;

/// Top-down 32 by 32 pixels in straight-alpha RGBA byte order.
pub type AppIcon = [u8; 32 * 32 * 4];

pub use classify::classify;
pub use model::{
    display_name_from_path, AppId, BatteryInfo, CoreError, Hwnd, MinuteBucket, ProcStats, Rect,
    Sample, UsageState, WindowInfo,
};
pub use period::{Period, WeekStart};
