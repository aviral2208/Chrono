//! Platform probing traits, test fakes, and Windows 10/11 implementations.

pub mod fakes;
pub mod gpu;
pub mod traits;

#[cfg(windows)]
pub mod windows_impl;

pub use fakes::{FakeResourceProbe, FakeWindowProbe};
pub use gpu::StubGpuProbe;
pub use traits::{GpuProbe, ProbeError, ResourceProbe, WindowProbe};
#[cfg(windows)]
pub use windows_impl::{WindowsResourceProbe, WindowsWindowProbe};
