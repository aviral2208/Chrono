# Windows measurement tools

Use the sampler from a second PowerShell session. It reads an existing PID and never controls the target. Keep raw output in the ignored `perf-results/` directory. See [the protocol](../../docs/perf.md) for workload definitions. Run `./scripts/perf/test-measure.ps1` for a smoke test.

## Optional system call trace

This is a separate diagnostic run. WPR can require elevation. The trace is system-wide, may contain private process details and can generate substantial disk traffic. Do not share the ETL or run this alongside a budget measurement. Check for existing recording sessions with `wpr.exe -status` and skip capture if another recording is active.

From the repository root in an elevated Windows PowerShell session with the tracker already running, use a short window. Ensure the output filename is new.

```powershell
New-Item -ItemType Directory -Force perf-results | Out-Null
wpr.exe -profiledetails ".\scripts\perf\syscalls.wprp!TrackerCalls" -filemode
wpr.exe -start ".\scripts\perf\syscalls.wprp!TrackerCalls" -filemode
if ($LASTEXITCODE -ne 0) { throw "Capture did not start" }
try { Start-Sleep -Seconds 15 }
finally { wpr.exe -stop ".\perf-results\calls.etl" }
```

Inspect the ETL in a Windows Performance Toolkit viewer that exposes kernel system-call entry events. Restrict the time range to the stable interval and filter by the tracker PID, including its threads. Count entries once, excluding return events. Check event loss and process attribution before accepting any count. Report calls per second and divide by an independently observed tick count only if available. For the stock 1 Hz tracker a per-second rate is only an approximation of calls per tick. If the viewer cannot resolve entries, record unavailable. A probe call can make many kernel calls.

For file activity repeat separately using the built-in `FileIO` profile and a different ETL filename. Filter by PID and test database, WAL and SHM paths. File writes and flushes are distinct from transaction commits. Delete private traces locally when analysis is complete.

## R5 release runs

Windows PowerShell 5.1 and PowerShell 7 are supported. From the
`scripts\perf` directory run `.\run-r5.ps1 -Seconds 60`.

Build once at the workspace root. Use an ordinary interactive Windows session
with access to WTS session information. Each invocation prints a unique
ignored directory. Keep it private because a live daemon captures actual
application identities. Leave power and session settings alone.

```powershell
cargo build --locked --release -p screentime-app -p screentime-cli -p screentime-daemon
./scripts/perf/run-r5.ps1 -Seconds 60
./scripts/perf/run-r5.ps1 -View Wallpaper -WithoutDaemon -Seconds 1800
./scripts/perf/run-r5.ps1 -View Topmost -Seconds 7200
./scripts/perf/run-r5.ps1 -View Dashboard -LargeHistory -Seconds 28800
./scripts/perf/run-r5.ps1 -Seconds 259200
./scripts/perf/summarize-r5.ps1 ./perf-results/r5-REPLACE
```

Run one at a time. The default is a tray daemon with a 30-second shutdown
margin. Use -TrackBackground to include windowless processes. GUI-only
runs seed seven days, or 400 with -LargeHistory, using the live clock.
Avoid starting another tracker from Settings. For all three enable the
widget in Dashboard. Record UTC boundaries of manual navigation, minimize,
cover, lock and restore in local notes. Analyze those windows separately.
Use a daemon-only run with a separately opened dashboard on the printed
run.db for the closing transition. Exit that dashboard before shutdown.
The runner closes only its own GUI and may terminate it after three seconds.
A killed shell can leave the GUI open. The daemon has its own deadline.

Keep the PowerShell process alive. Inspect run.json and samples.csv while
running and require finished.json plus sufficient valid time before acceptance.
Restart interrupted trials in a fresh directory. Compare initialBytes with
finalBytes after shutdown and inspect DB/WAL/SHM separately at 24 h.
The summary weights CPU and resident memory by time, uses nearest-rank
sample p95, and compares first and last samples per group. AC=1 means
plugged in. Idle means both endpoints report at least five minutes without
input. This proxy cannot distinguish lock or pause. Check manual notes
and Windows sleep events before accepting idle data. Gaps over seven
seconds or clock/awake discrepancies above 250 ms, threshold crossings
and unknown power/input are excluded. Short interruptions can escape
detection. Startup before the first CPU counter is excluded. Do not infer
first presentation or visibility from process survival.

Use `-FromSeconds 60 -ToSeconds 1800` on the summary to remove startup
or select a recorded phase. Only entire intervals inside the elapsed-time
window contribute. Use `-ToSeconds 86400` for the first day of a continuous
growth run. A partial CSV without finished.json remains provisional even
if a selected interval looks complete. In managed shells the process can
stop when the session ends. For sustained measurements keep a local
interactive PowerShell terminal open through the final shutdown marker.
