# screentime

A local-only, privacy-first Windows screen-time and resource tracker written in pure Rust.

`screentime` tracks, per application (grouping all PIDs sharing an executable path):
1. **Window/Activity State** (1-second resolution):
   - **Focused**: owns the active foreground window
   - **Visible**: has an uncovered, non-minimized, non-cloaked window
   - **Hidden**: minimized, fully covered by a higher z-order window, or DWM-cloaked (e.g., on another Virtual Desktop)
   - **Background**: running with no top-level window (opt-in via `--track-background`)
2. **Resource Telemetry** (3-second resolution):
   - Logical-core-normalized **CPU %**
   - Resident **Memory** (working set)
   - **GPU %** (stubbed as `None` in Phase 1; see *Known Limitations*)
   - **Estimated Battery Drain** (`mWh`, while discharging on battery)
3. **Exact Rollups & Queries** across `hour`, `day`, `week`, `month`, and `year` in local calendar time (stored as UTC).

---

## Architecture (Phase 1)

```text
crates/
  core/       Pure domain types (AppId, WindowInfo, Period, MinuteBucket) and `classify()`
  probe/      OS traits (WindowProbe, ResourceProbe, GpuProbe), Windows impl, and test fakes
  collector/  1s/3s sampling loop, injectable Clock, 1-minute in-memory aggregation
  storage/    SQLite (WAL mode), migrations, idempotent local-time rollups, 30-day pruning
  cli/        `screentime-cli` binary (`live`, `track`, `report`)
```

### Minimal Resource Footprint Design
Because `screentime` is designed to run continuously in the background:
- **Idle-first short-circuit**: `GetLastInputInfo` is checked first each second; when idle > 5 minutes, window enumeration and process/battery polling are skipped.
- **Early-out & zero-allocation probe loops**: `EnumWindows` skips invisible HWNDs via `IsWindowVisible` before any DWM/process calls, reuses stack UTF-16 buffers, and caches `(pid, creation_time) -> exe_path` to avoid repeated `OpenProcess` / `QueryFullProcessImageNameW` syscalls.
- **Selective `sysinfo` polling**: disables unused `sysinfo` features (`disk`, `network`, `component`, `gpu`, `user`) and refreshes only CPU, memory, and `exe` once per PID.
- **Event-driven sleep & batched SQLite writes**: waits on `mpsc::Receiver::recv_timeout` for instant Ctrl+C wakeup, flushes to SQLite once per minute in a single transaction, and runs SQLite in `WAL` mode with `synchronous = NORMAL`, `cache_size = -2000` (~2 MB cap), and `prepare_cached`.
- **Mathematically exact averages**: stores raw `sum` and `n` columns (`SUM(cpu_sum) / SUM(cpu_n)`), never averages of averages.

---

## Build, Test, and Run

Run from `screentime\` (using a Visual Studio / Rust MSVC environment on Windows):

```powershell
# Format check, strict Clippy, build, and run all unit tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cargo test --workspace
```

### CLI Commands

```powershell
# 1. Live 1-second terminal table (alt-tab, minimize, or cover windows to watch states update)
cargo run --release -p screentime-cli -- live
cargo run --release -p screentime-cli -- live --track-background --top 20

# 2. Continuous background collector writing to SQLite (%LOCALAPPDATA%\screentime\screentime.db)
cargo run --release -p screentime-cli -- track
cargo run --release -p screentime-cli -- track --track-background --db .\my-screentime.db

# 3. Query usage totals & weighted averages for a local calendar period
cargo run --release -p screentime-cli -- report --period hour
cargo run --release -p screentime-cli -- report --period day --top 15
cargo run --release -p screentime-cli -- report --period week --week-start monday
cargo run --release -p screentime-cli -- report --period month
cargo run --release -p screentime-cli -- report --period year
```

---

## Known Limitations

1. **Estimated Battery Drain**: Windows does not expose true per-process Watt/mWh counters. When on battery (`!is_charging`), `screentime` estimates per-app energy as:
   `system_discharge_rate_mw * (interval_hours) * (app_cpu / total_cpu)`.
   This omits display brightness, GPU, disk, and Wi-Fi radio draw and must be treated as an estimate only.
2. **GPU Utilization (`None`)**: `StubGpuProbe` returns `None` in Phase 1. Phase 2 plans to add Windows PDH `"GPU Engine"` counters per PID and optional NVML integration.
3. **Simple Rect Occlusion**: A window is classified as `Hidden` by occlusion only if its bounding rect is completely contained within a **single** higher z-order visible window's rect. Two side-by-side windows jointly covering a third window will leave the covered window classified as `Visible`.
4. **UWP / `ApplicationFrameHost.exe`**: `EnumChildWindows` resolves active UWP child PIDs (e.g., Calculator, Settings) when a child HWND exists; suspended or minimized UWP frames without an active child window may still attribute to `ApplicationFrameHost.exe`.
5. **Multi-Process Memory Summing**: Summing resident working-set memory across all PIDs of multi-process apps (like Chrome/Edge) can overcount shared pages/DLLs mapped into multiple child processes.
6. **Elevated Processes**: Processes running with higher privileges (e.g., `SYSTEM` or elevated Admin tools when `screentime-cli` is non-elevated) may deny `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` and are gracefully skipped and logged rather than panicking.
