# Tracker performance baseline

## R5 Windows measurements

The release roadmap supersedes the historical 1% goal and preview-era
restriction on sustained measurements. Use mean machine CPU below 0.5%
for idle daemon and below 0.75% for combined background, with mean
resident sets below 40 and 70 MiB respectively. Report p95 and peak too.
Summing processes counts shared pages twice. Count the shared GUI once.

| Stage | Workload | Duration |
|---|---|---|
| Pilot | Fresh tray daemon, then each UI mode separately | 1 min, repeat three times before comparisons |
| Screen | Daemon alone and after dashboard exit, inactive dashboard, navigation, minimized, wallpaper visible/covered, topmost, daemon with widget, all three | 30 min each |
| Confirm | Daemon, dashboard, widget, combined background and all three | 2 h then 8 h each |
| Growth | Daemon and daemon with widget separately | 72 h each with 24 h checkpoint |

Separate awake active and idle, AC and battery. Coordinate locked sessions
and UI actions with the operator. Repeat UI checks on a 400-day seeded copy.
Keep builds and synthetic loads outside measurements. Compare like modes
before changing refresh, enumeration, caching or rendering.

The earlier sampler buffers one PID until exit. A6 startup excludes launch,
and static GUI samples omit live polling. Current live.rs checks visibility
every second, requesting visible work at 5 s and widget-only work at 30 s.
Skipping a database poll does not prove zero timer or rendering work.
Separate instrumentation is needed for populated frames, navigation,
rendering, animation, cache hits, refresh counts and transaction frequency.
File length cannot count SQLite commits. AC status cannot measure energy.

## Historical evidence

Measured 2026-12-18 on `bbcc1be` (A2 base `591f8db`). Windows build 26300, Intel Core Ultra 7 255H, 16 logical processors, rustc 1.100.1 x86_64-pc-windows-msvc, release builds, PowerShell 7.7.0. Host load and power plan were uncontrolled.

**The tracker CPU and memory budgets are still unverified.** The automated measurements use accelerated synthetic inputs. The manual protocol below measures the actual Windows tracker.

| Goal | Current evidence |
|---|---|
| Tracker mean CPU below 1% of machine capacity | Pending active and idle runs |
| Tracker working set below 40 MiB | Pending mean, p95 and sampled peak |
| Zero heavy calls past 300 s of idle time | Passed for 1,800 fake idle ticks |
| Kernel syscall rate | WPR profile validated, no trace recorded |
| Static GUI near zero CPU, no minimized timers | Stage B |

## Reproduce

Run from the workspace root with the MSVC toolchain loaded. Keep concurrent builds, tracing and unrelated load out of the timed runs.

```powershell
cargo test --locked -p screentime-perf
cargo run --locked --release -p screentime-perf -- baseline
cargo run --locked --release -p screentime-perf -- scenario normal
cargo bench --locked -p screentime-perf
./scripts/perf/test-measure.ps1
```

Replace `normal` with any scenario below. The baseline command runs all eleven, including `tool-focus`. Criterion saves local statistics under `target/criterion`. Pin the revision, machine, power mode, scenario and toolchain when comparing results. Repeat an individual scenario at least three times, record the range, and rerun the full baseline after each change. Preserve accounting assertions and all workspace checks. A single noisy latency change is insufficient evidence for optimization.

## Synthetic collector

The real collector and aggregator run on a FakeClock starting at the Unix epoch, with one-second ticks and resource sampling every third tick starting at zero. No sleep or Windows probes. Each active scenario has a fixed foreground, synthetic 8 MiB per PID, 0.1% CPU per PID and 12 W system discharge for exercising estimated energy. Inputs repeat ten rectangles with every eighth window minimized. Occlusion uses disjoint rectangles with no minimized windows. Multi-PID groups all inputs into five executables. Churn changes all executable paths every 60 ticks. Background and storage-heavy enable windowless apps. Idle starts at 301 s of inactivity.

The first timing pass uses a counting sink. Elapsed ms covers that pass including setup, fake waits and teardown. Tick processing in microseconds excludes simulated waits and fixture regeneration, includes the last shutdown flush, and uses preallocated samples and nearest-rank percentiles. Windows/processes are input counts. Each non-idle run wrote 30 batches and credited 1,799 focused seconds except long-running, which wrote 1,440 and credited 86,399. The initial sample establishes a baseline. Each emitted row is checked for a maximum of 60 state seconds.

| Scenario | Windows/PIDs | Ticks | Elapsed ms | Mean μs | p50 | p95 | p99 | App-minute rows |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| idle | 20/150 | 1,800 | 0.396 | 0.102 | 0.1 | 0.1 | 0.1 | 0 |
| light | 5/50 | 1,800 | 24.466 | 13.464 | 4.3 | 31.8 | 82.7 | 150 |
| normal | 20/150 | 1,800 | 67.251 | 37.222 | 14.5 | 79.8 | 203.7 | 600 |
| heavy | 75/400 | 1,800 | 224.523 | 124.536 | 55.0 | 284.4 | 563.0 | 2,250 |
| background | 20/300 | 1,800 | 255.825 | 141.932 | 59.1 | 333.8 | 749.9 | 9,000 |
| occlusion | 150/200 | 1,800 | 288.978 | 160.388 | 113.6 | 330.1 | 559.2 | 4,500 |
| multi-pid | 30/250 | 1,800 | 90.476 | 50.145 | 17.4 | 127.1 | 250.1 | 150 |
| churn | 20/150 | 1,800 | 61.043 | 33.215 | 14.3 | 73.8 | 93.6 | 600 |
| long-running | 20/150 | 86,400 | 3,139.433 | 36.258 | 14.6 | 80.1 | 191.3 | 28,800 |
| storage-heavy | 50/300 | 1,800 | 292.863 | 162.497 | 85.4 | 386.5 | 559.5 | 9,000 |

Output `calls` gives idle checks / snapshots / foreground / process / battery calls. Idle recorded 1,800/0/0/0/0 with no writes. All short active cases recorded 1,800/1,800/1,800/600/600. Long-running recorded 86,400/86,400/86,400/28,800/28,800. A process sample can cover hundreds of PIDs. These are trait calls, not kernel syscalls.

Three further standalone normal runs measured 43.950, 49.906 and 39.257 μs mean. Their p95 values ranged from 100.2 to 194.3 μs. Counts and requested bytes agreed across runs. Idle times approach the timer resolution.

## Rust allocations and fake probe costs

A separate pass counts successful Rust allocation and reallocation requests on the collector thread using a harness-only System wrapper. Bytes count full requested sizes, including resized buffers. Net B is signed allocated minus released bytes during measured ticks before collector destruction. It excludes initialization, fixture replacement during waits, other threads, SQLite native allocations and OS resources. It cannot establish a leak or predict process RSS. Timed passes disable counting but still pass through the wrapper. Replay runs just the corresponding fake calls, including cloned vectors and paths, in separate timing and allocation passes. Do not subtract replay percentiles from collector latency.

| Scenario | Requests/tick | B/tick | Net B | Replay μs/tick | Replay requests/tick | Replay B/tick |
|---|---:|---:|---:|---:|---:|---:|
| idle | 0 | 0 | 0 | 0.038 | 0 | 0 |
| light | 100.18 | 4,825.81 | 6,084 | 0.934 | 28.00 | 2,045.00 |
| normal | 323.89 | 16,357.37 | 37,210 | 2.995 | 91.33 | 6,843.33 |
| heavy | 988.36 | 51,288.11 | 124,282 | 9.611 | 284.67 | 21,268.33 |
| background | 729.13 | 52,932.73 | 284,258 | 5.667 | 141.33 | 11,043.33 |
| occlusion | 1,175.87 | 71,890.99 | 128,610 | 19.349 | 368.00 | 25,893.33 |
| multi-pid | 435.15 | 23,640.14 | 4,114 | 5.121 | 144.67 | 10,843.33 |
| churn | 326.31 | 17,051.32 | 832,932 | 2.943 | 91.33 | 6,890.00 |
| long-running | 323.80 | 16,335.30 | 37,210 | 3.590 | 91.33 | 6,843.33 |
| storage-heavy | 909.13 | 61,674.73 | 285,698 | 7.175 | 201.33 | 15,093.33 |

Net bytes were unchanged between normal and long-running with fixed identities. Churn showed a larger balance. Follow up with private-memory measurements over a longer changing workload before attributing this to any particular cache.

## File-backed SQLite

A third collector pass writes a new temporary WAL database. It checks the write tick against each minute edge and the last shutdown tick, compares totals with the counting pass, and verifies focused seconds at minute, hour and day granularity. The harness runs UTC incremental hour and full day rollups every 15 writes, including a final partial minute. The CLI schedules maintenance using elapsed real time, so these are controlled storage workloads. Times are cumulative across each run. Peaks are individual file lengths sampled after batches, before close. Both migrated empty databases were 53,248 bytes.

| Scenario | Batch writes | Write ms | Rollup pairs | Rollup ms | Peak DB / WAL / SHM bytes | Closed DB bytes | Growth bytes |
|---|---:|---:|---:|---:|---|---:|---:|
| long-running | 1,440 | 745.947 | 96 | 46.864 | 2,428,928 / 4,243,632 / 32,768 | 2,428,928 | 2,375,680 |
| storage-heavy | 30 | 35.176 | 2 | 5.566 | 53,248 / 3,613,272 / 32,768 | 835,584 | 782,336 |

The 24-hour synthetic workload grew by 2.27 MiB after close for 20 stable apps. The 30-minute background case covers 300 apps. Neither predicts real daily growth under different app churn, idle periods, retention or checkpoint behavior. WAL file length can stay constant while SQLite reuses pages.

## Criterion and dependency costs

The workspace test command smoke-tests the nine benchmark cases once each. Use `cargo bench` for timed measurements.

Criterion 0.7.0 measured pure code in the optimized bench profile with 100 samples per case, 3 s warm-up and roughly 5 s collection. Times below give the estimate and reported lower/upper bounds in μs. Aggregation cases cover a full minute of 20 visible apps and a single resource sample of 250 PIDs across five apps. Fixture construction is outside the timed loop.

| Case | Estimate μs | Interval μs |
|---|---:|---:|
| classify covered 20 | 4.6661 | 4.5443–4.7878 |
| classify disjoint 20 | 5.1795 | 5.0393–5.3244 |
| classify covered 150 | 36.727 | 35.651–37.872 |
| classify disjoint 150 | 51.072 | 49.396–52.852 |
| aggregate minute | 86.771 | 83.074–90.722 |
| aggregate resource sample | 50.364 | 49.539–51.357 |

The workspace lockfile went from 636 packages to 637 with the harness and 647 with Criterion. Criterion is dev-only with default features off. It adds test/bench compilation and artifacts. The standalone release harness measured 2,327,040 bytes. No production crate depends on it. The CLI normal dependency tree retained 125 distinct printed lines before and after Criterion. No production binary size delta was measured.

## A3 classification comparison

On 2026-12-18 I compared fresh release runs on the same machine at `69b0bb4` and `13302a5` plus the A3 harness changes. The earlier tables remain historical. Run `baseline` on both revisions, then alternate the three scenarios below for three rounds. Each cell shows the median of the three mean tick times and their range in µs. The last column compares median per-run p95 in µs.

| Scenario | Before | After | Mean change | p95 before → after |
|---|---:|---:|---:|---:|
| normal | 32.970 (32.504–36.134) | 35.516 (33.148–48.801) | +7.7% | 71.7 → 87.2 |
| background | 139.085 (134.336–142.326) | 134.757 (128.993–141.790) | −3.1% | 334.8 → 298.0 |
| occlusion | 143.498 (137.447–159.108) | 152.862 (142.286–159.254) | +6.5% | 242.1 → 264.2 |

Normal p95 initially rose 21.6%. Five additional alternating runs gave normal 33.974 µs (32.797–41.384), median p95 71.5 µs, and tool-focus 35.043 µs (33.120–44.416), median p95 75.0 µs. The initial increase did not persist. Host load was uncontrolled.

All ten original scenarios kept the same allocations and bytes per tick to printed precision and made zero tool lookups. Idle made zero heavy calls and allocations. The synthetic day retained 86,399 focused seconds, 1,440 writes and 2,375,680 bytes of growth.

The new `scenario tool-focus` replaces normal foreground with a filtered handle belonging to the same app. It recorded 1,800 lookups, 1,799 focused seconds and 600 rows. Allocations rose from 323.89 to 328.89 per tick (+174 bytes), including fake path cloning.

For paired Criterion runs use `cargo bench --locked -p screentime-perf --bench classify --bench aggregation -- --save-baseline before-a3` before and replace `--save-baseline` with `--baseline` after.

| Case | Before µs | After µs |
|---|---:|---:|
| covered 20 | 4.0300 | 4.3961 |
| disjoint 20 | 4.4261 | 4.7138 |
| covered 150 | 31.687 | 36.278 |
| disjoint 150 | 44.476 | 44.787 |
| aggregate minute | 85.966 | 80.562 |
| aggregate resource sample | 56.182 | 51.571 |

Criterion initially estimated +12.6% for covered 150. Two repeats against the saved baseline measured 32.366 and 31.748 µs (+4.3% and +0.6%, final p = 0.14). The timed classifier and benchmark source were unchanged and exclude both probe paths. These runs do not establish a persistent slowdown.

Run `cargo bench --locked -p screentime-perf --bench ownership` for six synthetic frame observations with three eligible PIDs. First success took 67.614 ns, second success 70.954 ns and all misses 41.658 ns. Misses skip successful path construction. These figures include copying observations. Actual Win32 enumeration and process lookup costs remain unmeasured.

## Manual Windows protocol

Use two terminals at the repo root. Build once. Use a new disposable DB per run. Never commit local DBs, raw traces, paths, process names or CSVs. The test tracker still collects real app identities. Stop with Ctrl+C after sampling to flush pending data.

```powershell
# Terminal 1
cargo build --locked --release -p screentime-cli
New-Item -ItemType Directory -Force perf-results | Out-Null
./target/release/screentime-cli.exe track --db ./perf-results/active.db

# Terminal 2, with exactly one tracker CLI running
$tracker = @(Get-Process -Name screentime-cli)
if ($tracker.Count -ne 1) { throw "Select the tracker PID manually" }
./scripts/perf/measure.ps1 -TrackerPid $tracker[0].Id -DurationMinutes 20 -DatabasePath ./perf-results/active.db -CsvPath ./perf-results/active.csv
```

Record revision, hardware, OS, power plan, AC/battery, approximate app counts and workload. Use five-second samples. Compare counter deltas over actual elapsed time. Average CPU is 100 × process CPU seconds / (elapsed seconds × logical processors). Working set is resident memory in MiB. Private bytes, handles and thread counts provide additional context. Sampled peaks can miss brief spikes. Measure closed DB length before and after a full day separately.

| Run | Method | Status |
|---|---|---|
| Startup | Start the sampler immediately, 1 minute. Record any delay. | Pending |
| Active | 20 minutes of normal work after warm-up, include a rollup | Pending |
| Idle | Leave the PC awake with no input for 15 minutes. Analyze only samples entirely after 300 s idle. | Pending |
| Background | Repeat active with `--track-background` for 20 minutes | Pending |
| Extended | At least 60 minutes for memory trends, 24 hours for real daily growth | Pending |

Use a fresh output path for each run. For the idle CSV discard the first interval crossing the threshold and compute a duration-weighted CPU mean from the remaining rows. Note sleep or input interruptions. For actual syscall and file activity see [the separate ETW procedure](../scripts/perf/README.md). WPR recognized both kernel keywords. No system-wide trace was started.

Sampler validation used a separate accelerated `scenario long-running` process for six one-second samples. Mean CPU was 6.20% on 16 logical processors and mean working set was 5.65 MiB. The synthetic loop deliberately skips waiting and excludes live probes. These values only validate the measurement pipeline. No real tracker budget verdict is available yet.

## A5 analytics and icon baseline

Measured 2026-12-19 on the Windows host above in release mode (UTC+05:30).
Host load and power were uncontrolled. The before run used the tagged code
plus documentation at `649b622`. The after run includes A5 and the WAL demo
correction. The CLI grew from 4,138,496 to 4,244,480 bytes (+105,984 bytes,
2.56%). This includes new CLI commands, SQLite backup and Windows GDI support.
No new external package was added. Analytics is a development dependency of
the performance crate.

Three alternating runs per scenario, median of mean tick times in µs with
the observed range. Allocations per tick were unchanged at printed precision.

| Scenario | Before | A5 | Allocations |
|---|---:|---:|---:|
| Normal | 31.922 (31.555–33.062) | 31.289 (30.994–32.151) | 323.89 |
| Background | 116.091 (115.718–117.466) | 114.347 (113.442–117.035) | 729.13 |
| Occlusion | 134.743 (132.172–136.304) | 136.413 (135.140–138.556) | 1175.87 |
| Idle | 0.100 (0.094–0.105) | 0.103 (0.096–0.110) | 0 |

The ranges overlap. The full eleven-scenario baseline passed. The synthetic
day retained 1,440 writes, 96 rollups and 2,375,680 bytes of closed-file growth.
These results do not verify real daemon CPU or RSS budgets.

### Reproduce

Use a fresh file for the seed command. The example assumes the reference
instant and the active local hours of this fixture in UTC+05:30.

```powershell
cargo build --release --locked -p screentime-perf -p screentime-cli
1..3 | ForEach-Object {
    foreach ($scenario in 'normal','background','occlusion','idle') {
        .\target\release\screentime-perf.exe scenario $scenario
    }
}
.\target\release\screentime-perf.exe baseline
.\target\release\screentime-cli.exe seed-demo --db target/a5-demo.db --days 400 --seed 42 --at 2025-03-14T12:00:00Z
cargo run --locked --release -p screentime-perf --example analytics -- target/a5-demo.db
```

The 400-day WAL database took 1.55 s to generate and occupied 41,259,008
bytes after close. The two calendar years covering 2024 and 2025 returned
48,672 minute and historical hour observations. Their focused total matched
the independently queried day rollups at 13,162,200 s. The reference instant
for the charts is one minute before the exclusive seed cutoff.

These are new A5 paths. No equivalent Phase 1 timing exists. Each row reports
21 iterations on one machine, including result disposal. Read timings use an
open reader after fixture validation. Other analytics rows use the in-memory
snapshot. Top five spans the full fixture. Detail compares calendar years.

| Operation | Median µs | p95 µs |
|---|---:|---:|
| Two-year read and summary | 50442.2 | 53793.5 |
| Summary alone | 123.6 | 270.9 |
| Hour read and series | 92.3 | 135.5 |
| Day read and series | 730.2 | 1319.1 |
| Week read and series | 4250.9 | 5685.2 |
| Month read and series | 14843.3 | 16088.5 |
| Year read and series | 35808.2 | 37713.4 |
| Top five | 712.6 | 818.4 |
| Per-app detail | 860.1 | 991.8 |
| 365-day heatmap | 9166.1 | 9332.9 |
| Day timeline | 55.7 | 100.3 |
| Explorer extraction without app cache | 456.3 | 663.4 |
| Cached SQLite icon lookup | 11.6 | 16.6 |

After tightening schema validation at reader open I repeated the example
on the same database. Median two-year read and summary was 50.22 ms, year
read and series 34.84 ms, uncached extraction 472.3 µs and cached icon read
5.9 µs. The timing loop excludes reader construction.

The first Explorer extraction in the table run took 1.385 ms. OS caches were
uncontrolled. Adding 100 icons to a separate closed-file fixture grew SQLite
by 462,848 bytes including page overhead. Extraction is explicit and offline.
The two-year read dominates the summary, supporting the planned GUI worker
thread. No GUI responsiveness inference was tested.

## A6 comparison

A5 base `59ece7d` on the same Windows host. Three alternating release scenario
runs with uncontrolled load. Median mean tick in µs (range), allocations/tick.

| Scenario | Before | Allocations |
|---|---:|---:|
| Normal | 32.952 (32.100–33.247) | 323.89 |
| Background | 151.285 (134.804–153.606) | 729.13 |
| Occlusion | 147.872 (142.183–179.896) | 1175.87 |
| Churn | 36.385 (32.586–37.047) | 326.31 |
| Idle | 0.101 (0.097–0.106) | 0 |

Repeat the A5 loop adding churn before idle. Use fresh isolated paths for
database scenarios and measurements. Real daemon measurements remain pending.

A6 release build at `044f36c`, with the benchmark maintenance adapter updated
during verification. The Windows subsystem binary measured 3,219,968 bytes.

| Scenario | After µs (range) | Allocations/tick |
|---|---:|---:|
| Normal | 36.601 (34.942–37.040) | 323.81 |
| Background | 134.124 (121.068–137.069) | 728.97 |
| Occlusion | 142.775 (138.733–146.443) | 1175.84 |
| Churn | 32.903 (32.130–39.039) | 324.14 |
| Idle | 0.096 (0.094–0.097) | 0 |

Normal rose 11.1%. Five extra runs yielded 36.486 µs (32.964–37.781).
Treat the increase as unresolved. This harness exercises the collector with
fake probes. It excludes the tray, native notifications and icon worker.
The full baseline passed with 86,399 focused seconds, 1,440 transactions,
96 maintenance passes, 2,375,680 bytes of growth, 576.744 ms writing and
44.253 ms rolling up. The previous benchmark path left persistent dirty
markers behind. The updated adapter calls refresh_dirty and checks no work
remains. Idle made no heavy calls and allocated zero bytes.

Run `cargo run --release --locked -p screentime-perf --example maintenance`.
The WAL fixture writes one observation per hour, changes one minute and
reopens the database. It asserts one hour and day written, zero on repeat
and matching aggregate totals after a full rebuild. Timings include commit.

| History | Incremental ms | Full ms |
|---|---:|---:|
| 30 days | 1.62 | 1.18 |
| 365 days | 1.68 | 16.70 |
| 1,095 days | 1.62 | 60.58 |

These are single-run costs for a sparse fixture. At 30 days the full pass
was faster. The churn test retained 100,000 excluded paths before C2 and zero
afterwards. Both disposable caches stayed within 1,024 identities. Nonzero
fractional balances and pending writes have separate lifetimes and can grow.

### A6 Windows process measurements

M1 startup, 2026-12-19, release tray process on a fresh database. Started the
sampler about 0.7 s after launch. Thirty two-second intervals over 60.014 s on
16 logical processors gave 0.0325% mean machine CPU, 0.1298% peak interval CPU,
18.48 MiB mean working set, 18.48 MiB p95 and 19.50 MiB sampled peak.
Private bytes increased 0.19 MiB. Peaks were 349 handles and six threads.
This short startup observation excludes process creation and does not establish
the sustained budgets.

## G1 · Native dashboard spike

Reproduce with a fresh isolated filename. The spike deliberately requires
--db and shows the local Monday week of 14–20 December 2026. It reads once,
with no refresh timers. Friday has no synthetic observations and Sunday
is outside the seed. Neither gap indicates a drawing failure.

```powershell
cargo build --release -p screentime-cli -p screentime-app
New-Item -ItemType Directory -Force .scratch
target/release/screentime-cli.exe seed-demo --db .scratch/g1.db --days 40 --seed 42 --at 2026-12-20T00:00:00+05:30
target/release/screentime-app.exe --db .scratch/g1.db
```

Windows release, Slint 1.19.1, 1152 × 752 logical (1440 × 940 at 125%).
Three alternating fresh processes per renderer, normal OS caches. Startup
is elapsed launch to a visible focused bar sampled in the client area
at 31.5% width and 80% height (blue minus red above 24, 2 ms requested
poll interval). This includes presentation and part of the entrance fade.
It is a proxy for first populated frame, not cold boot or a cache flush.
Working set is the median of run means over ten 500 ms samples after
a one-second settle. CPU is process kernel plus user seconds divided by
elapsed seconds, with one logical core equal to 100%.

| Renderer | Startup ms, in run order | Median ms | Working set MiB | 5 s CPU % by run |
| --- | --- | ---: | ---: | --- |
| Winit default (FemtoVG preferred) | 416.2, 341.3, 348.2 | 348.2 | 111.69 | 0, 8.12, 0 |
| Winit software | 110.8, 76.8, 96.6 | 96.6 | 30.92 | 0, 3.12, 6.87 |

An independent 20 s check after three seconds of settling used explicit
renderer names. FemtoVG consumed 390.625 ms in 20.084 s (1.94% of a core,
0.12% of this 16-thread machine). Software consumed 343.75 ms in 20.061 s
(1.71% of a core, 0.11% machine). Desktop activity was uncontrolled.
These short runs do not prove zero idle work. Both rendered the chart and
KPI correctly. Prefer software for startup and working set. Use
SLINT_BACKEND=winit-femtovg or winit-software to override. Recheck with
interactive lists, resizing and visible-only refresh before final selection.
Minimized behaviour with refresh is unverified. No daemon budgets were tested.

## Chrono Overview benchmark gate

Follow the [preview instructions](development.md#chrono-desktop-preview).
Windows release, Winit software, synthetic week of 14–20 December 2026.
Set CHRONO_PREVIEW_SIZE to 1280x800 and SLINT_SCALE_FACTOR to 1 for this
measurement. After a 3 s settle, six working-set samples at roughly 5 s
intervals were 35,459,072 to 35,463,168 bytes (33.82 MiB). Windows reported
no increase in process CPU time over 30.087 s. This is below the measurement
resolution in this run, not a guarantee. The immutable preview has no live
refresh, and there was no interaction during sampling. No daemon budgets
were assessed.

The weekly fixture contains 2,389 focused minutes across six observed
dates. Weighted CPU rounds to 3.2%, memory to 781 MiB and estimated energy
to 74.10 Wh. Direct Slint input diagnostics exercised keyboard period
switching, appearance, row activation and state mode. Series order and
labels supplement colour. The light palette uses darker slate to reduce
confusion with teal under simulated red-green deficiencies.

At 150% the minimum 900 × 600 logical client requires 1350 × 900 physical
pixels. Review captures use Slint scaling, not a Windows monitor change.

## Home and standalone widget idle sample

On 2026-12-20, ran the Windows release executable twice against the isolated
chrono-review.db fixture with the software renderer at scale 1. Allowed three
seconds after launch, then sampled working set every five seconds three times
and compared process TotalProcessorTime over that interval. Each window
responded to all checks and closed normally.

| Window | Mean working set | CPU time delta |
| --- | ---: | ---: |
| Home 1280 × 800 | 34.3 MiB | 0 ms |
| Widget 320 × 166 | 24.9 MiB | 0 ms |

These short, static samples exclude startup and interaction. The counter can
miss small amounts of work. Working set includes shared pages. Repeat with a
live refresh source before drawing battery or long-term memory conclusions.

### R5 pilot evidence, 2026-12-23

Base a051817 plus local R5 changes, locked release, Windows 26300, 16
logical processors. The eleven-scenario synthetic baseline passed. Normal
mean was 36.113 microseconds, idle had zero heavy calls, and 86,400
accelerated ticks took 3.214 s in the counting pass. The separate SQLite
pass wrote 1,440 batches with 96 rollups and grew by 2,375,680 bytes.
These do not measure sustained process cost.

The [R5 runner](../scripts/perf/README.md#r5-release-runs)
completed a 10 s smoke and a separate 60.01 s wallpaper widget pilot
on AC with seven synthetic days and default software renderer. The latter
reported idle at both ends of each interval, 0.0407% machine CPU, mean
24.44 MiB, p95 and peak 24.46 MiB, private delta -0.14 MiB, handle delta
-3 and peak 11 threads. Uncontrolled load, restricted desktop, placement
and lock state unconfirmed. No budget verdict or optimization decision.
A synthetic paired CSV confirmed simultaneous sums and gap exclusion.

Both tray and no-tray daemon attempts failed during the initial Windows
session query (0x80070005). Repeat on an interactive desktop with WTS
access. Keep fail-closed behavior. Combined live sampling remains unverified.

### R5.3 and R5.4 large-history comparison, 2026-12-23

The earlier 1,800 s wallpaper trial ended after 325.70 s without a
completion marker. Exclude it from sustained evidence. A repeat isolated
daemon launch returned 0x80070005 at the initial session query.

On the same host, use the A5 400-day seed command with a fresh file,
then build the locked release analytics example before and after changing
Reader::snapshot. Alternate new then old on the identical fixture for
three rounds. Each invocation takes 21 samples per operation. Normal OS
caches, uncontrolled load. Values below are medians of run medians in ms.
The earlier A5 fixture numbers are historical and differ from this seed.

| Operation | Original | New | Reduction |
|---|---:|---:|---:|
| Two-year snapshot and summary | 80.308 | 53.060 | 33.9% |
| Day read and series | 0.742 | 0.530 | 28.6% |
| Week read and series | 3.834 | 2.887 | 24.7% |
| Month read and series | 9.903 | 7.601 | 23.2% |
| Year read and series | 38.592 | 24.084 | 37.6% |

Two-year medians ranged from 66.55 to 98.79 ms before and 48.98 to
53.69 ms after. Summary alone took under 0.2 ms in the initial pilot.
Storage now sorts the owned rows in place by timestamp and normalized
AppId after releasing the SQLite cursor. This avoids sorting repeated
path strings in SQLite. The writer already stores the normalized key.
Range selection and resolution precedence are unchanged. Each run returned
50,959 observations and 8,469,900 focused seconds matching day rollups.
The updated harness also checked strict ordering and uniqueness on a
separate pass. These timings cover reads and analytics, excluding UI
presentation, startup and tracker activity.

The rebuilt wallpaper widget completed 60.004 s on a fresh 400-day
live-clock fixture without the daemon. Twelve idle-proxy samples on AC
averaged 0.0195% machine CPU and 25.55 MiB resident, with p95 and peak
25.84 MiB, private delta -0.11 MiB, handle delta -5 and peak 11 threads.
The closed database stayed at 30,892,032 bytes. Placement and actual
session lock state were unverified. Different fixture sizes prevent a
direct comparison with the seven-day widget pilot.

### R5 interactive daemon pilot, 2026-12-23

Windows PowerShell 5.1, Windows build 26300, 16 logical processors, AC,
default tracking, no GUI, fresh database. Recomputed all 12 active samples
from the saved CSV. In 60.01 s the daemon averaged 0.0277% machine CPU
and 19.55 MiB resident. Both p95 and sampled peak were 19.61 MiB.
Private memory changed by -0.48 MiB, handles by -6, peak threads six.
The completion marker confirmed successful shutdown after the 30 s
margin with 81,920 bytes in the closed database. This verifies the
interactive launch path only. No idle intervals or combined samples.

### R5.5 daemon and wallpaper widget, 2026-12-23

Interactive Windows 26300, 16 logical processors, AC, default backend,
fresh database, default tracking. Run with `-View Wallpaper -Seconds 1800`.
All 360 intervals paired across two stable PIDs over 1,800.01 s. All were
active by the input proxy. No excluded intervals. Shutdown confirmed with
110,592 bytes in the closed database.

| Process | Machine CPU | Mean MiB | p95 MiB | Peak MiB | Private delta MiB | Handle delta |
|---|---:|---:|---:|---:|---:|---:|
| Daemon | 0.0271% | 20.03 | 20.23 | 20.73 | +0.27 | -6 |
| Widget process | 0.0401% | 26.62 | 27.16 | 27.17 | +0.33 | -11 |
| Simultaneous sum | 0.0672% | 46.66 | 47.34 | 47.78 | +0.60 | -17 |

The combined means meet both targets in this scenario. Using whole
intervals within elapsed seconds 0-601, 600-1201 and 1200-1801 gives
45.85, 46.86 and 47.24 MiB mean combined working set. Check whether this
increase levels off over 2 h and 8 h. No idle, lock, battery or long-term
growth conclusion. Window coverage was not recorded.
