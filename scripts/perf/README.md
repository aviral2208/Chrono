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
