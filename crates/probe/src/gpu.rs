//! GPU utilization probe stub.

use std::collections::HashMap;

use crate::traits::{GpuProbe, ProbeError};

/// Stub [`GpuProbe`] returning no GPU measurements (`None` per process).
///
/// TODO(phase-2): Implement Windows per-PID GPU utilization without external tools:
/// 1. Query Windows Performance Data Helper (PDH) `"GPU Engine"` counters
///    (`\GPU Engine(pid_*)\Utilization Percentage`) using `PdhOpenQueryW` /
///    `PdhAddEnglishCounterW` / `PdhCollectQueryData` and aggregate across engines per PID.
/// 2. Optionally integrate NVML (via `nvml-wrapper`) on NVIDIA systems for dedicated
///    process GPU utilization and VRAM accounting when available.
#[derive(Debug, Default, Clone, Copy)]
pub struct StubGpuProbe;

impl StubGpuProbe {
    /// Creates a new stub GPU probe.
    pub fn new() -> Self {
        Self
    }
}

impl GpuProbe for StubGpuProbe {
    fn sample_gpu(&mut self) -> Result<HashMap<u32, f32>, ProbeError> {
        Ok(HashMap::new())
    }
}
