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
| M2 tray controls | PASS on retest. User screenshot showed Tracking, Pause tracking, unchecked background and startup options, both folder commands and Exit. |
| M3 pause and resume | PASS. User confirmed pause and resume. Read-only minute totals showed 9 focused seconds at 16:27, no rows at 16:28 even after resume, then 6 focused seconds at 16:29 (10:57–10:59 UTC). |
| M4 duplicate daemon | PASS. At 16:30:39 (11:00:39 UTC), a second bounded release daemon exited 1 with `already tracking`. Original daemon remained running. |
| M5 competing CLI tracker | PASS. At 16:30:47 (11:00:47 UTC), release CLI `track` exited 1 with `already tracking`. Original daemon remained running. |
| M6 background toggle | PASS. User confirmed enabling and then disabling. Read-only background totals for 16:32–16:35 local (11:02–11:05 UTC) were 0, 3,284, 1,859 and 0 app-seconds. The first full minute after disabling still recorded 59 focused seconds. |
| M7 lock and unlock | PASS on short retest. User confirmed unlock. At 17:22 and 17:23 local (11:52 and 11:53 UTC), focused time was 46 and 44 seconds. No Kernel-Power 42/107/506/507 events during the retest. The 30-second focus gap is consistent with the lock. Exact lock duration was not logged. |
| M8 sleep and wake | PASS. Tracking recovered after ordinary sleep. User confirmed the Paused tooltip persisted across a separate sleep and unlock. |
| M9 Explorer recovery | PASS. Explorer restarted at 17:38:41 local (12:08:41 UTC). The same daemon survived. User saw the restored icon showing Paused despite an earlier resume attempt. Selecting Resume again changed the tooltip to Tracking. SQLite recorded 58 focused seconds at 17:45 (12:15 UTC). |
| M10 reversible startup | PASS. Initially absent. User enabled startup. At 19:45:37 local (14:15:37 UTC), the HKCU Run string matched the release executable, same isolated database by file identity and 30-day retention. Background tracking and the diagnostic timer were omitted. After the user disabled startup, the value was absent at 19:48:31 (14:18:31 UTC). The same daemon remained running. |
| M11 sign-in | Deferred by user. Startup registration was removed after M10. |
| M12 exit and flush | PASS. User selected Exit. The daemon logged shutdown at 19:52:27 local (14:22:27 UTC) and exited. SQLite retained 27 focused seconds for the final partial minute after 60 seconds in the preceding minute. |
| M13 concurrent report | PASS. At 19:53:04 local (14:23:04 UTC), the release CLI hourly report returned 21 lines and exit code 0 while the bounded daemon remained live on the same isolated database. The daemon stopped at 19:53:11 (14:23:11 UTC) with exit code 0. |
| M14 resource measurements | Deferred by user. Sustained CPU and memory budgets remain unverified. |

### M2 tray click repair

The user initially saw no menu with either mouse button. A direct right-button
release failed while a queued release opened the popup. After routing both
through the window callback, both displayed a native menu on the release
restart at 16:25:23 local (10:55:23 UTC), 2026-12-19.

### M7 initial run

No usage rows at 17:19 or 17:20 local (11:49 or 11:50 UTC), then 59 focused
seconds at 17:21. Kernel-Power 506/507 showed overlapping Modern Standby
from 17:19:32 to 17:20:56 (11:49:32–11:50:56 UTC), prompting the short retest.

### M8 sleep and wake

User confirmed wake. After two brief standby cycles, Kernel-Power 506/507
showed Modern Standby from 17:28:13 to 17:30:07 local (11:58:13–12:00:07 UTC).
The same daemon remained running with no new log entries. Read-only totals
showed 8 focused seconds at 17:28, no rows at 17:29 and 51 focused seconds
at 17:30. Minute totals cannot establish exact transition timing.

With manual pause enabled, Kernel-Power 506/507 recorded a further standby
from 17:34:50 to 17:35:22 local (12:04:50–12:05:22 UTC). At 17:35:38 the
latest stored minute was still 17:31. The same daemon remained running.
