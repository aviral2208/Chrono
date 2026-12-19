# A6 daemon verification

Phase A on feature-daemon at `044f36c`, based on `59ece7d`. All 13 commits
passed format, strict Clippy and the workspace suite. Desktop process tests
require Windows session access. Final automated count 85. The synthetic
[comparisons](perf.md) include a normal tick increase awaiting investigation.

## Phase B

Use an isolated database and a release build. Keep raw telemetry under
ignored perf-results. No registry changes or system-wide traces without
specific approval. Record actual observed outcomes below.

| Step | Result |
|---|---|
| M1 headless start | PASS. The release process logged startup and survived one minute without a main window. User confirmed no console appeared and the tooltip read `Screentime - Tracking`. |
| M2 tray controls | Pending |
| M3 pause and resume | Pending |
| M4 duplicate daemon | Pending |
| M5 competing CLI tracker | Pending |
| M6 background toggle | Pending |
| M7 lock and unlock | Pending |
| M8 sleep and wake | Pending |
| M9 Explorer recovery | Pending |
| M10 reversible startup | Pending |
| M11 sign-in | Pending |
| M12 exit and flush | Pending |
| M13 concurrent report | Pending |
| M14 resource measurements | Pending |
