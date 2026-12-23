# Chrono for Windows · v1.0 release tracker

Work on `codex/windows-release` from `e45e972`. Check a box only after verifying
the result. Record evidence below and carry open issues into the next phase.
Version labels are planned checkpoints. Create tags only for reviewed builds.
Keep the existing v0.1.0-phase1 tag. Packaging and publication are separate decisions.

## R0 · Baseline and scope · v0.2

- [x] Audit the workspace, lockfile, platform dependencies and storage contract.
- [x] Freeze Windows x64 scope and document known gaps below.
- [x] Configure Windows CI for formatting, strict Clippy, tests and release binaries.
- [ ] Confirm the first hosted run after push. Recheck interactive tests on a Windows desktop.

Ship tracking, four window states, CPU, memory, estimated battery, calendar
history, customizable Home, Overview, Apps and details, Activity, Settings,
tray, widget, themes and motion. Defer GPU, goals, categories, export,
browser integration, auto-update, additional widgets, macOS and Linux.

### Baseline audit

The GUI uses Slint 1.19.1 with private motion APIs and winit window access.
Keep those versions aligned. The collector and widget use native Windows
APIs. The SQLite reader (rusqlite 0.43) validates schema versions 2–4.
The writer owns migrations to v4. Keep the existing per-user path and schema
through R1. Keep SQL in storage and icon extraction in probe. See
[analytics](adr/0001-analytics.md) and [daemon](adr/0002-daemon.md).
This is a source and dependency inventory. An advisory and licence review
is still due before distribution.

The baseline required a seeded path, fixed the clock and Home date, showed
a permanent demo badge and cached reports by range. Activity cached 365 days
indefinitely. The standalone widget read once. The daemon key could stay
missing after first launch. No root licence texts, installer or release
workflow were present. Keep diagnostics and preferences out of Git.

## R1 · Live data · v0.3

- [x] Open the shared tracker path without arguments. Keep explicit isolated demo mode.
- [x] Show local dates and genuine daemon status. Recover from unavailable storage.
- [x] Refresh visible data on commits. Preserve navigation, search, details and activity selection.
- [x] Handle calendar boundaries, minimize and restore, and independent widget updates.
- [x] Verify with an isolated writer, fixed preview and all workspace checks.

Show only committed observations. Allow one flush interval plus the refresh
interval. Never add speculative seconds to historical totals.

## R2 · Application lifecycle · v0.4

- [x] Offer tracking or read-only use on first launch. Remember the choice per database.
- [x] Start, stop and restart from Settings. Restore pause, retention and background on restart.
- [x] Activate one dashboard and widget per database, Windows session and demo/live mode.
- [x] Restore the dashboard from the tray. Separate tracking on app launch from sign-in.
- [x] Release dashboard models and worker caches while keeping the widget alive.
- [x] Report a lost tracker, allow manual recovery and await a clean exit before restart.
- [x] Check the release pair in a fresh directory with developer tools off PATH.
- [ ] At installer validation, exercise sign-in and uninstall on a disposable Windows profile.
      Keep the normal workstation's startup configuration untouched.

## R3 · Settings and widget · v0.5

- [x] Persist system theme, launch page, bounds, close behaviour, idle timeout and retention.
- [x] Add display selection, drag lock and recovery of out-of-range widget coordinates.
- [x] Handle foreground borderless fullscreen windows and skip shell-cloaked widgets.
- [ ] Verify physical display switching and disconnect, Win+D, virtual desktops and
  fullscreen transitions on Windows in both widget modes. Include mixed DPI.
- [ ] Exercise Windows light/dark changes and each close action interactively.
- [x] Data location and size, confirmed deletion, privacy explanation, About and credits.

## R4 · Accuracy · v0.6

- [x] Validate focus, tiled overlap, multiple processes, background and cloaking on synthetic inputs.
- [x] Exercise idle thresholds, pause through unlock and overlapping suspension controls in tests.
- [x] Verify restart, failed writes, retention, rollback and recovery on isolated inputs.
- [x] Verify real elevated windows and switching virtual desktops on Windows.
- [x] Confirm lock, unlock, sleep, resume and hibernation on the current release pair.
- [x] Verify abrupt process loss and recovery with disposable profile directories and database.
- [x] Check calendar boundaries, [time-zone issues D2/D8](backlog.md) and totals across view models.
- [x] Compare CPU and memory against Windows measurements and keep energy labelled as estimated.

## R5 · Performance · v0.7

- [ ] Follow the [measurement protocol](perf.md) for active, idle, battery and locked sessions.
- [ ] Measure dashboard, daemon and widget separately and together for 30 min, 2 h and 8 h.
- [ ] Check 24/72-hour growth, large histories, database size, startup and hidden refreshes.
- [ ] Target daemon under 40 MiB and 0.5% idle CPU, combined background under 70 MiB and 0.75%.

## R6 · UI and branding · v0.8

- [ ] Check keyboard, both themes, motion, long names and errors at 100–200% DPI, 768p–4K.
- [ ] Finalize icon sizes, executable resources, product name, first launch and version display.

## R7 · Packaging · v0.9

- [ ] Build per-user installer and portable ZIP. Verify clean install, upgrade and uninstall.
- [ ] Preserve existing history and preferences. Verify startup removal and data retention.
- [ ] Review dependencies, signing, notices, MIT/Apache texts, Inter and Slint attribution.

## R8 · Beta and release candidate

- [ ] Publish reviewed v0.9.0-beta builds, collect feedback and use daily for a week.
- [ ] Verify on additional Windows machines. Resolve release blockers and retest v1.0.0-rc.1.

## R9 · GitHub release · v1.0.0

- [ ] Audit history for personal data. Refresh README, screenshots, privacy and support docs.
- [ ] Add changelog, security and contributor guides, issue templates and a release workflow.
- [ ] Build from a reviewed tag, sign as configured, package, checksum and verify downloads.
- [ ] Review draft release, notices and known limitations before manual publication.

## Verification log

- Baseline e45e972 had 85 passing tests. Prior [daemon evidence](verification-daemon.md)
  and static widget measurements do not establish live release performance.
- 2026-12-23 · R0 commit b9f2db0 passed format, strict workspace Clippy
  and 85 tests on Windows. Hosted CI has not run yet.
- 2026-12-23 · R1 built the app, daemon and CLI with the locked release
  profile. A temporary diagnostic build used the same UI and storage APIs
  with disposable SQLite files. The fixed preview showed 19 December,
  3h48 daily and 39h49 weekly. The live dashboard started with a missing
  file, opened an empty database on retry and displayed one, two and three
  synthetic minutes as a separate writer committed. Home, Overview and
  Activity agreed at three minutes. Apps showed the synthetic executable.
  The standalone widget moved from one minute at 2 s to three at 33 s.
- In a second case a Windows exclusive file lock produced an unavailable
  state. Releasing the lock restored the one-minute report automatically.
  A simulated clock advanced while minimized. On restore the current day
  moved from 19 to 20 December. Selecting 19 December manually kept that
  date selected when the clock advanced to 21 December.
- R1 used isolated paths only. Real first-run consent and daemon startup
  were deferred to R2. Verify sustained use and physical sleep in R4/R5. The
  dashboard checks every five seconds while visible. With only a widget
  active, the reader checks every 30 seconds. With neither visible nor
  enabled there are no scheduled database reads.

### R2 · 2026-12-23 · Windows lifecycle

- A temporary Slint driver exercised the same app code and the release daemon
  against new database paths with a 30-second deadline per worker. Declining
  left the database absent. Start created it. Pause survived restart. Stop
  disabled tracking on dashboard launch. A subsequent Start reconnected.
  The log recorded three starts and three clean stops, including Quit Chrono.
- Two widget requests activated the existing UI. Closing the dashboard left
  the widget and tracker active and cleared the dashboard models. Delivering
  the left-click notification to the matching test tray restored the dashboard
  and loaded fresh data. The notification was injected in the test session.
- Two unmodified release executables launched from a fresh directory with
  only Windows directories on PATH. A fresh launch left tracking off. With
  the saved opt-in, the duplicate exited successfully and the original stayed
  responsive. Closing it left the bounded daemon running until its deadline.
  This check used the development laptop. A clean VM is still due in R7.
- A four-second worker deadline exercised loss of the coordinator and manual
  recovery. Chrono reports the disconnect instead of silently restarting
  collection. R4 covers abrupt daemon termination. Whole-machine power loss
  remains unverified and needs a disposable VM or dedicated test machine.
- Sign-in is disabled in bounded dashboard runs. Existing registration tests
  use a fake store. No real Run-key changes, personal database access or
  startup registration were needed. Sustained widget memory measurements
  belong to R5.

### R3 · 2026-12-23 · Settings and widget

- Built the locked Windows release pair. Temporary instrumented builds ran
  with a 30-second tracker limit and disposable copies of the seeded database.
  No real sign-in registration, desktop switches or system theme changes.
- Read back the running tracker's policy before and after Apply & restart.
  Idle changed from 10 to 15 minutes and retention from 90 to 30 days.
  Pause survived. Two starts and two clean stops appeared in the test log.
  If a stored sign-in command differs, review it in the tray before signing in.
- Restored Activity, system theme selection, minimize preference and a
  1280×800 dashboard at (32, 42). On the single available display, a locked
  widget at (90000, 80000) recovered to (1600, 974) and saved that position.
  These checks used seeded preferences. Hardware checks above remain open.
- Inspected Slint snapshots of Settings. Clicked Clear history, Cancel, then
  Clear history and Delete permanently on the test copy. SQLite integrity
  passed. Apps, minutes, hours, days and pending rollups were empty.
  Preferences survived. The file remained allocated as expected.
- Formatting, strict workspace Clippy and all 85 workspace tests passed.

### R4 · Accuracy verification

- Locked release builds of the dashboard, CLI and daemon passed, along with
  formatting, strict Clippy and all 85 workspace tests. Coverage included
  idle gating, clock rewind, overlapping suspension reasons, pause through
  unlock, retry after write failure, rollback and delayed daily maintenance.

- Run `cargo run --locked --release -p screentime-perf --example accuracy`.
  The synthetic fixture checks two front PIDs, a fully covered window, a
  one-pixel gap, cloaking and background toggling. The classifier now checks
  joint coverage, still assuming opaque rectangular windows.
- Six local days reconciled across fresh SQL, summaries, rankings, series,
  heatmap and timeline inputs after restart, rollup and pruning. Lord Howe
  had 1,470 and 1,410 minutes, New York had 1,380 and 1,500, and Kolkata
  had 1,440 on leap day and year end. These are data checks, not GUI replay.
- A disposable v4 copy produced the same annual CLI report after migration
  to v5 and pruning. Three paused, trayless two-second daemon runs verified
  startup maintenance. An injected mismatched zone produced a CLI warning
  and preserved the pending minute. Resetting the test marker let the next
  launch roll up all 12 seconds. SQLite integrity checks passed. No system
  time zone or personal database was changed. See the backlog for legacy limits.
- A synthetic process alternated half a second busy and half a second asleep.
  After warmup the probe averaged 3.074% CPU over seven samples. Windows
  TotalProcessorTime advanced 3.5 seconds in 7.11 seconds on 16 logical CPUs
  (3.077%). Both median working sets were 34,693,120 bytes. This short
  comparison does not establish the R5 performance budgets. Dashboard and
  detail labels identify energy as estimated.
- [Earlier M7 and M8](verification-daemon.md) exercised physical lock and
  ordinary sleep on an older build. The guided run below repeats these on
  the R4 release pair.

### R4 · Guided Windows checks on d6eb265

- The standard tracker recorded 39 focused seconds for Task Manager in
  the first sampled minute. Windows reported an elevated process token.
  Task Manager stayed uncloaked, so the separate desktop check used Chrono.
- The user switched to an empty virtual desktop and confirmed that the
  release dashboard disappeared. Windows reported shell cloaking for
  19 seconds and foreground focus on both sides of the switch. The 17:01
  local bucket recorded 20 focused, 15 visible and 25 hidden seconds for
  Chrono. Hidden seconds can also include coverage by other windows.
- Abruptly terminated only a bounded release daemon after a minute commit.
  Restart reacquired the writer lock. Four committed rows matched the
  pre-termination sample and four new rows were written. Minutes, hours and
  days each reported 41 focused seconds and 60 CPU and memory samples.
  Integrity and foreign keys passed and the pending queue emptied. Used
  redirected profile directories under the current Windows account, not a
  new Windows account. A forced exit can still lose unflushed seconds.
- On 23 December 2026, the test tracker reported suspension from 17:03:30
  to 17:04:00 local during Win+L. It recorded 26 focused seconds in the
  lock minute and 60 in the following minute.
- Windows Kernel-Power events 506 and 507 bracketed Modern Standby from
  17:05:05 to 17:06:35. The two affected minutes contained 1 and 15 focused
  seconds, consistent with the awake portions. No minute exceeded 60 seconds.
- Paused at 17:06:55. Windows reported hibernation (events 42 and 107,
  target and effective state 5). Chrono transitioned from paused to paused
  and suspended, then back to paused after unlock. Neither 17:07 nor 17:08
  had usage rows. Explicit resume at 17:09:07 produced 17 focused seconds
  before shutdown. The dashboard remained responsive and the daemon exited 0.
- SQLite integrity and foreign keys passed with no pending rollups. Minute,
  hourly and daily totals each contained 396 focused, 128 visible and 1,488
  hidden app-seconds, with 680 CPU and 680 memory samples. The live database
  was isolated from personal history. R4 is closed for this release pair.
