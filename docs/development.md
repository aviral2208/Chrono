# Chrono development guide

Chrono tracks, per application (grouping all PIDs sharing an executable path):
1. **Window/Activity State** (1-second resolution):
   - **Focused**: owns the active foreground window, including an eligible floating tool palette. Filtered palettes do not cover other apps for visibility accounting.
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

## Architecture

```text
crates/
  core/       Pure domain types (AppId, WindowInfo, Period, MinuteBucket) and `classify()`
  probe/      OS traits (WindowProbe, ResourceProbe, GpuProbe), Windows impl, and test fakes
  collector/  1s/3s sampling loop, injectable Clock, 1-minute in-memory aggregation
  storage/    SQLite (WAL mode), migrations, idempotent local-time rollups, 30-day pruning
  analytics/  Pure calendar series, comparisons, rankings, app detail, heatmaps and timelines
  daemon/     Per-user Windows tray and tracking coordinator
  cli/        `live`, `track`, `report`, `seed-demo` and Windows `cache-icons`
  app/        Slint dashboard and widget using read-only tracker snapshots
  perf/       Standalone synthetic collector workloads and dev-only Criterion benchmarks
```

See [performance baselines and the Windows measurement protocol](perf.md) for reproducible commands, measured costs and outstanding real-machine checks.

### Minimal Resource Footprint Design
Because Chrono is designed to run continuously in the background:
- **Idle-first short-circuit**: `GetLastInputInfo` is checked first each second; when idle exceeds the threshold (default 5 minutes), window enumeration and process/battery polling are skipped.
- **Window filtering and path caching** — `EnumWindows` skips invisible windows before DWM and process queries. The probe still calls `OpenProcess` and checks the process creation time to guard against PID reuse. A cache hit saves a `QueryFullProcessImageNameW` call. Snapshots still allocate memory for the window list and executable paths. The Windows probe leaves titles empty.
- **Selective `sysinfo` polling**: disables unused `sysinfo` features (`disk`, `network`, `component`, `gpu`, `user`) and refreshes only CPU, memory, and `exe` once per PID.
- **Event-driven sleep & batched SQLite writes**: waits on `mpsc::Receiver::recv_timeout` for instant Ctrl+C wakeup, flushes to SQLite once per minute in a single transaction, and runs SQLite in `WAL` mode with `synchronous = NORMAL`, `cache_size = -2000` (~2 MB cap), and `prepare_cached`.
- **Mathematically exact averages**: stores raw `sum` and `n` columns (`SUM(cpu_sum) / SUM(cpu_n)`), never averages of averages.

---

## Build, Test, and Run

Use Windows x64, stable Rust with the MSVC toolchain, Visual Studio C++
Build Tools and a Windows SDK. Run these commands from the repository root
in PowerShell 5.1 or 7 in a Windows MSVC development shell.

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

# 2. Continuous background collector writing to SQLite (%LOCALAPPDATA%\screentime\data\screentime.db)
cargo run --release -p screentime-cli -- track
cargo run --release -p screentime-cli -- track --track-background --db .\my-screentime.db

# 3. Query usage totals & weighted averages for a local calendar period
cargo run --release -p screentime-cli -- report --period hour
cargo run --release -p screentime-cli -- report --period day --top 15
cargo run --release -p screentime-cli -- report --period week --week-start monday
cargo run --release -p screentime-cli -- report --period month
cargo run --release -p screentime-cli -- report --period year
```

Both `track` and `report` use the same default database. If the local app data directory is unavailable, they fall back to `screentime.db` in the working directory. At the default log level, `track` prints the selected path in the startup log's `db` field.

Only one `track` process can own a database at a time. It holds an exclusive OS lock on a neighboring file such as `screentime.db.lock`. The empty file stays on disk after exit. Windows releases the lock when the process ends, including after a crash. You can run `report` while tracking.

---

## Windows dashboard

For a local presentation build on Windows, run `.\scripts\build-local.ps1`
from the repository root with the Rust toolchain installed. Open
`Chrono-local\Chrono Demo.lnk` for 400 days of synthetic history with a
fixed date, or `Chrono-local\Chrono.lnk` for normal use. Both shortcuts
point to the same release dashboard. Keep the folder in place because
the shortcuts use absolute paths. Exit the dashboard and tray before
running the script again to refresh the build. Existing demo data is
preserved. This preview stays available after cleaning Cargo outputs.

Build with `cargo build --locked --release -p screentime-app -p screentime-daemon`.
Keep both executables in the same directory. Open
`target\release\screentime-app.exe` without arguments to read the same
database as the daemon. On first launch choose **Start tracking** to run the
local collector now and on subsequent dashboard launches, or **Continue
without tracking** to browse existing history. You can change that choice
in Settings. Starting with Windows requires a separate opt-in.
The dashboard opens read-only and retries if the file is missing or busy.
Use `--db <path>` to override the path. This also uses the current clock.

Changes appear after a writer commits. Allow a minute for the collector
and about five seconds for a visible dashboard to check the database.
Minimized or hidden dashboards suspend database polling unless a widget
is enabled. A widget running alone checks every 30 seconds. The tray
connection indicator is specific to a matching daemon. CLI collection
can update the database without a tray connection.

## Chrono desktop preview

Use a new, isolated demo path. The review clock is fixed at 19 December
2026, 17:35 UTC+05:30. Run the seed step once.

```powershell
New-Item -ItemType Directory -Force .scratch
cargo run --release -p screentime-cli -- seed-demo --db .scratch/chrono-review.db --days 400 --seed 42 --at 2026-12-19T17:35:00+05:30
cargo run --release -p screentime-app -- --demo --db .scratch/chrono-review.db
```

Use Ctrl+K for Quick actions. Choose a view, press / for app search,
1 through 5 for a period, or L or D for appearance. In Settings (Ctrl+,),
use Ctrl+Left and Ctrl+Right to change tabs. Chrono animations default to On
independently of Windows. Toggle them in **Settings → Application → Animations**.
Chrono opens on Home (Ctrl+0). Choose Customize to arrange modules. Append
`--widget` to the demo command to open just the widget, optionally with
`--on-top`. Use Ctrl+1 for Overview, Ctrl+2 for Apps, or Ctrl+3 for Activity.
Press / to find applications by name or path. Select a column to sort and
an app to inspect its resource history. Escape closes the detail drawer.
Activity shows 365 local dates. Pick a date to view simultaneous app lanes.
Recent observations are grouped into 10-minute totals and older ones retain
hourly precision. Use Left and Right to step by one day and T for today.

On Overview and Apps, keys 1–5 select hour through year,
Left and Right move between periods, and T returns to today (the review date with --demo).
Focus the chart and press Left or Right to inspect buckets. Daily averages
include observed zero days and exclude missing days. The optional stack
counts simultaneous applications separately. The battery estimate is in Wh.

Open Settings with Ctrl+, to customize Chrono. Application remembers your
theme (including Windows system colors), motion, starting page, last window
bounds and close action. Choose Close dashboard, Minimize or Quit Chrono.

Widget can sit above other windows or stay near the wallpaper, hiding for
maximized and foreground fullscreen apps on its display. Cycle displays
with the display button. Lock dragging still allows explicit X/Y moves.
Coordinates use physical desktop pixels and can be negative.

Data & privacy shows the database path and size including the SQLite WAL.
Stop tracking before clearing history. Confirming removes all app records,
icons and usage at every resolution from a current-format database. This
keeps preferences, logs and the database file. SQLite may reuse freed space
without shrinking the file. Demo mode disables deletion.

Tracker lets you set the idle timeout and raw minute retention. Applying
changes restarts a running tracker. Shorter retention can permanently
remove older minute detail while keeping hourly and daily summaries.
Review Start with Windows in the tray after changing startup options.
Use Start, Pause, Resume, Restart or Stop to manage a matching tracker.
Pause preserves the session. Stop also disables tracking on dashboard launch.
Restart preserves manual pause, background tracking, idle timeout and retention. If the
tracker exits unexpectedly, check Settings and start it again. Demo mode
disables tracking commands.

Opening the same database again activates the existing dashboard. By default, closing
the dashboard keeps the daemon and any enabled widget running. The widget
arrow reopens the dashboard. Quit Chrono in Settings or the tray ends the
session for this database and asks the tracker to flush pending data. The
next launch still honors the saved launch preference. For a temporary
diagnostic database pass `--db <isolated-path> --run-for 30` to bound
each dashboard-launched tracker. This does not limit the dashboard itself.

## Windows daemon

Build with `cargo build --locked --release -p screentime-daemon`. Start
`target\release\screentime-daemon.exe` to use the same database as CLI tracking.
For a separate run use `--db .\target\trial\usage.db`. Options include
`--track-background`, `--idle-minutes 5`, `--retention-days 30` and `--debug`. For diagnostics
pair `--no-tray` with `--run-for 60`. Only one writer can own a database.
The notification icon uses the Chrono clock. Look for the
Chrono tooltip in hidden icons. Left-click to open the dashboard. Right-click
to pause, resume, toggle background tracking, open folders or quit. Pause survives lock and sleep transitions.

Start with Windows is opt-in. The menu saves an absolute launch command under
the current user's Run key, including the current database, idle timeout, retention and
background option. Use the menu to remove or update a stale registration.
The daemon writes up to five 2 MiB logs in the database's adjacent logs folder.
The collector retries transient writes. Check the tray and logs for failures.
A forced kill may lose pending data. Background icon checks are limited to
four candidates per active minute, with a day between checks per executable.

## Analytics and offline tools

Use an explicit, separate demo path. This example creates 400 days through the
current minute. For repeatable history supply the same `--at` RFC3339 instant,
seed, day count and local zone. The generator leaves gaps and includes synthetic
CPU, memory and estimated energy, with no GPU samples.

```powershell
cargo run --release -p screentime-cli -- seed-demo --db .\target\demo.db --days 400 --seed 42
cargo run --release -p screentime-cli -- report --db .\target\demo.db --period year
```

**`--force` replaces all history in an existing compatible database.** By default
the command rejects nonempty files. Both maintenance commands acquire the
tracker lock. Stop tracking first. Keep demo and tracker paths separate and
avoid hard-link aliases. Generation builds the history in memory before
backing up and enabling WAL. Larger day counts increase peak memory use.

Run `cargo run --release -p screentime-cli -- cache-icons --db .\my-screentime.db`
on a trusted existing Windows tracker database. It stores missing icons only
and can be rerun to retry unavailable executables. It uses drive-letter EXE
paths shorter than 260 UTF-16 units. Synthetic paths normally have no icon.
Icons are optional 32×32 straight-alpha RGBA. The daemon checks modification times on fixed drives. The CLI only fills missing icons.

Writable opens upgrade the schema to v5. Back up a closed database before
upgrading. Use matching writers for each schema. Reader and CLI report use
read-only snapshots with v2–v5 and never migrate. Open older files with the
current tracker first. The writer refreshes dirty hours and days atomically
and checks retention on local date changes, including after suspension.

For analytics, resolve `Window::ranges` in the writer's zone, then pass
`previous.start..current.end` to `Reader::snapshot`. Use the same snapshot for
`Ranges::compare`, `Window::detail` and `Window::series`. Filter to the desired
interval before calling `summary` or `rank`. For `heatmap`, include all 365
local dates through the reference date. `timeline` preserves concurrent app
states. Only focused seconds represent overall screen time. See the
[architecture decision](adr/0001-analytics.md).

The reader selects minutes where available and historical hours after pruning.
Ranges must include whole stored buckets. A pruned hour stays a single point.
Empty series have no points. Sparse populated series preserve gaps. A day may
contain 23 or 25 hourly points. Fractional clock changes can produce a short
point. V5 stores the actual duration of each new rollup. Percent changes are unavailable for zero bases.
The local tracker records its first known time zone after upgrade. If the
zone changes or cannot be resolved, it continues to store raw minutes and
defers rollups and pruning. History may grow beyond the configured retention
window. Check Data & privacy for a warning. Returning to the recorded zone
allows maintenance to resume. There is no automatic conversion of older
aggregates. See the [backlog](backlog.md) for remaining limits.

## Known Limitations

1. **Estimated Battery Drain**: Windows does not expose true per-process Watt/mWh counters. When on battery (`!is_charging`), Chrono estimates per-app energy as:
   `system_discharge_rate_mw * (interval_hours) * (app_cpu / total_cpu)`.
   This omits display brightness, GPU, disk, and Wi-Fi radio draw and must be treated as an estimate only.
2. **GPU Utilization (`None`)**: `StubGpuProbe` returns `None` in Phase 1. Phase 2 plans to add Windows PDH `"GPU Engine"` counters per PID and optional NVML integration.
3. **Rectangular occlusion**. Several higher windows can jointly cover an app.
   Chrono treats window bounds as opaque rectangles. Transparent and irregular
   windows can still be misclassified.
4. **UWP / `ApplicationFrameHost.exe`** — The probe ranks visible child processes by the largest area a child rectangle shares with the frame, breaking ties by lower PID. It skips failed process lookups and uses the host when no candidate resolves. This heuristic can favor a large helper window. Suspended or minimized frames may have no usable child.
5. **Multi-Process Memory Summing**: Summing resident working-set memory across all PIDs of multi-process apps (like Chrome/Edge) can overcount shared pages/DLLs mapped into multiple child processes.
6. **Elevated Processes**: Processes running with higher privileges (e.g., `SYSTEM` or elevated Admin tools when `screentime-cli` is non-elevated) may deny `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` and are gracefully skipped and logged rather than panicking.
