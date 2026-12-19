//! Platform probing traits, test fakes, and Windows 10/11 implementations.

pub mod activity;
pub mod fakes;
pub mod frame;
pub mod gpu;
pub mod traits;

#[cfg(windows)]
pub mod windows_impl;

pub use fakes::{FakeResourceProbe, FakeWindowProbe};
pub use gpu::StubGpuProbe;
pub use traits::{GpuProbe, ProbeError, ResourceProbe, WindowProbe};
#[cfg(windows)]
pub use windows_impl::{WindowsResourceProbe, WindowsWindowProbe};

/// Optional offline lookup. Missing files or unsupported icons return None.
pub trait IconProbe {
    /// Local executable revision, if available for safe offline extraction.
    fn revision(&self, _path: &std::path::Path) -> Option<i64> {
        None
    }
    /// Extract the first application icon at 32 by 32 pixels.
    fn icon(&self, executable: &std::path::Path) -> Option<screentime_core::AppIcon>;
}
/// Deterministic icon source for offline tests.
#[derive(Default)]
pub struct FakeIconProbe {
    /// Explicit local fixtures indexed by path.
    pub icons: std::collections::HashMap<std::path::PathBuf, screentime_core::AppIcon>,
}
impl IconProbe for FakeIconProbe {
    fn icon(&self, executable: &std::path::Path) -> Option<screentime_core::AppIcon> {
        self.icons.get(executable).copied()
    }
}

#[cfg(windows)]
mod icon;
#[cfg(windows)]
pub use icon::WindowsIconProbe;
#[cfg(windows)]
pub mod session;
