# Chrono for Windows · v1.0 release tracker

Work on `codex/windows-release` from `e45e972`. Check a box only after verifying
the result. Record evidence below and carry open issues into the next phase.
Version labels are planned checkpoints. Create tags only for reviewed builds.
Keep the existing v0.1.0-phase1 tag. Packaging and publication are separate decisions.

## R0 · Baseline and scope · v0.2

- [x] Audit the workspace, lockfile, platform dependencies and storage contract.
- [x] Freeze Windows x64 scope and document known gaps below.
- [x] Configure Windows CI for formatting, strict Clippy, tests and release binaries.
- [x] Recheck the daemon process tests on a Windows desktop.
- [x] Confirm the [first hosted Windows run](https://github.com/aviral2208/Chrono/actions/runs/51598509055) on main.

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
- [x] Exercise all three dashboard close actions with isolated settings.
- [ ] Exercise Windows light/dark changes interactively.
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

- [x] R5.1 audit at `a051817`. See the [measurement matrix](perf.md#r5-windows-measurements).
- [ ] Follow the [measurement protocol](perf.md) for active, idle, battery and locked sessions.
- [ ] Measure dashboard, daemon and widget separately and together for 30 min, 2 h and 8 h.
- [ ] Check 24/72-hour growth, large histories, database size, startup and hidden refreshes.
- [ ] Target daemon under 40 MiB and 0.5% idle CPU, combined background under 70 MiB and 0.75%.

## R6 · UI and branding · v0.8

- [ ] Check keyboard, both themes, motion, long names and errors at 100–200% DPI, 768p–4K.
- [ ] Finalize icon sizes, executable resources, product name, first launch and version display.

## R7 · Packaging · v0.9

- Local presentation preview prepared during the R5 pause with
  `scripts/build-local.ps1`. The copied dashboard opened with the demo
  shortcut arguments and closed cleanly. This is separate from installer
  and distribution verification.
- [x] Build [per-user MSI and portable ZIP previews](packaging.md), verify
  package contents and compute SHA-256 checksums.
- [x] Validate the 0.1.0 and 0.1.1 fixture tables with ICE. Repeat for release candidates.
- [ ] Test clean install,
  sign-in, repair, in-use upgrades, rollback and uninstall on a disposable VM.
- [ ] Preserve existing history and preferences. Verify startup removal and data retention.
- [ ] Review dependencies, signing, notices, MIT/Apache texts, Inter and Slint attribution.

## R8 · Beta and release candidate

- [ ] Publish reviewed v0.9.0-beta builds, collect feedback and use daily for a week.
- [ ] Verify on additional Windows machines. Resolve release blockers and retest v1.0.0-rc.1.

## R9 · GitHub release · v1.0.0

- [x] Review local history and advertised remote tips for personal data. Refresh README, screenshots, privacy and support docs.
- [x] Maintainer approved preserving the existing Git identities for future public display.
- [ ] Repeat the history and hosted content scan immediately before visibility changes.
- [x] Confirm the origin of the Chrono logo and both README screenshots.
- [x] Confirm MIT OR Apache-2.0 for the original code, logo and demo screenshots. Aviral Varma is the copyright holder and publisher.
- [x] Select GitHub private vulnerability reporting for public source releases and document the private preview contact process.
- [ ] Immediately after an authorized visibility change, enable [GitHub private vulnerability reporting](https://docs.github.com/en/code-security/security-advisories/working-with-repository-security-advisories/configuring-private-vulnerability-reporting-for-a-repository) and verify the form from a non-maintainer account.
- [x] Add changelog, security and contributor guides, issue templates and a release workflow.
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

### R5 progress, 2026-12-23

- R5.2 added isolated release launch, five-second CSV checkpoints, power
  and idle grouping, gap filtering and paired reporting. Extended standalone
  daemon diagnostics to 72 h plus one minute. GUI-only smoke passed.
  Live pairing and application-level timings remain open.
- R5.3 [pilot results](perf.md#r5-pilot-evidence-2026-12-23) cover synthetic
  collection and a one-minute seeded widget only. Review the 30-minute
  wallpaper trial under ignored perf-results before counting any duration.
- Locked builds, fmt and strict Clippy passed. Full no-fail-fast run passed
  83 of 85. Both daemon process failures require a desktop retest after
  WTS access denied and the missing session window. No R5 gate closed.

### R5.3 and R5.4 partial progress, 2026-12-23

- The earlier 30-minute trial ended at 325.70 s. Excluded from acceptance.
  The new 400-day wallpaper pilot completed 60 s at 25.55 MiB mean.
  The summary supports elapsed-time windows for reviewing distinct phases.
- [Large-history comparison](perf.md#r53-and-r54-large-history-comparison-2026-12-23)
  across three alternating rounds reduced median two-year snapshot and
  summary from 80.31 to 53.06 ms. Kept sorting in storage after interning.
  Verified ordering, uniqueness, focused totals and all 11 synthetic scenarios.
- WTS access denied again. Live daemon, paired and sustained gates remain
  open. Resume with a 60 s daemon pilot from interactive PowerShell before
  the 30-minute matrix. No R5 budget claimed.
- R5 runner and summary now support Windows PowerShell 5.1. Validated
  with an isolated seeded widget. The daemon still needs interactive WTS access.
- Interactive daemon pilot succeeded on 2026-12-23. Verified 12 active AC
  intervals and clean shutdown against the local files. Mean CPU 0.0277%,
  mean working set 19.55 MiB. R5.5 next pairs daemon and wallpaper widget.
  Idle, sustained and combined acceptance remain open.
- R5.5 verified the [30-minute wallpaper pair](perf.md#r55-daemon-and-wallpaper-widget-2026-12-23)
  on active AC. All 360 intervals paired, 0.0672% machine CPU and 46.66 MiB
  mean combined resident memory. Both targets met for this configuration.
  Repeat for 2 h with an awake idle segment and compare memory trends.
  Other configurations and sustained gates remain open.

### R6 Windows branding and visual review, 2026-12-23

The two-hour R5 trial is deferred by request. Other R5 gates remain open.
The app and daemon embed the same SVG as the tray and widget, rasterized
at 16, 20, 24, 32, 40, 48, 64, 96, 128 and 256 px. Both local copies
matched their locked release builds. Checked each embedded icon group and
image resource plus Windows version metadata. Both builds identified
Chrono at the Cargo version then in use (0.1.0). The provisional company
label was later replaced with Aviral Varma. No signing identity implied.
The build uses Windows SDK rc.exe. Set RC for a nonstandard SDK location.

First launch now explains collection, background use and optional Windows
startup. Updated About credits. Captured first launch at 900x600 dark 100%
and 1440x960 light 150%, and seeded Home at 1366x768 light 100%.
A temporary Slint review executable exercised Ctrl+1/2/3 and Ctrl+comma
from Home on synthetic data. Reviewed the five views at 1366x768 light
125% and 3840x2160 dark 200% via renderer snapshots. Native 4K capture
was cropped and excluded. Local images are under Chrono-local/Review.
These are simulated scale checks. Physical DPI changes, complete keyboard
focus and widget checks, error states and About layout still need review.
Fmt and strict Clippy passed. 83/85 tests passed, with the same two
restricted-session daemon failures. Packaging and publication remain open.

### R6 keyboard navigation and recovery, 2026-12-23

- Replaced the misleading Search button with Quick actions (Ctrl+K).
  Added period and view selection, app search, appearance and motion
  controls. Ctrl+Left and Ctrl+Right cycle Settings tabs. Focus rings
  render above button fills and the menu wraps Tab and Shift+Tab.
- An offline dashboard offers a direct path to Tracker settings and a
  manual retry through the existing worker. Demo mode hides the local
  history path. Unmatched app searches offer Clear search.
- At 900x600, exercised the Slint keyboard routes on isolated demo data.
  Reviewed all five Settings tabs, Year with a four-digit hour total,
  unmatched search, light and dark menus, Enter to disable animations,
  focus wrapping and Escape. Restoring a missing synthetic file and
  invoking retry populated Home before the next scheduled check.
  Added 11 review captures under Chrono-local/Review. Rebuilt both local
  shortcuts and verified both executable hashes against the release build.
- Formatting and strict Clippy passed. 83/85 tests passed. The two daemon
  subprocess checks still require interactive Windows access. Physical
  monitor and DPI transitions, extreme names, locale coverage, real
  tracker recovery and wider keyboard traversal remain open. R5 two-hour
  trial stays deferred.

### R7 local packaging preview

- Built Windows x64 0.1.0 per-user MSI (12,476,416 bytes) and portable ZIP
  (12,926,853 bytes). These are unsigned internal previews. Recomputed both
  published-to-disk hashes against dist/SHA256SUMS.txt. No network publication.
- Both packages contain seven matched payload files. Expanded the embedded
  MSI cabinet and ZIP and compared contents with the static runtime builds.
  Checked MSI context, paths, shortcut, startup lookup and upgrade mappings.
  No dynamic VCRUNTIME or MSVCP imports observed. PowerShell 5.1 and 7
  packaging exercised. The extracted launcher opened from a path with spaces,
  created isolated preferences in Data and rejected a missing daemon.
- Reviewed the Slint About widget at 900x600. Included MIT, Apache, Inter
  and third-party notices covering 317 package versions. Targeted RustSec
  checks only. Full audit, rights review and signing decisions remain open.
- Format and strict Clippy passed. Workspace 83/85 passed. The same two
  daemon process tests require an interactive desktop. No installation or
  registry changes on the normal profile. See docs/packaging.md for the VM
  lifecycle matrix, including the unverified startup removal guard.

### Publication preparation, 2026-12-24

- Checked 74 commits and 441 distinct file contents reachable from local
  refs, plus the current non-ignored tree. Pattern checks covered common
  tokens, keys, email addresses, local paths and data filenames. Reviewed
  both offline demo screenshots. Confirm author and committer email
  visibility before publication. Repeat against all remote refs before
  changing visibility. Keep the existing tag and history intact.
- Added the demo walkthrough, development guide, privacy and reporting
  policies, contributor guide, changelog and issue templates. Follow
  [SECURITY.md](../SECURITY.md) for the current reporting process.
- The Windows preview workflow requires a reviewed tag matching the numeric
  package version with optional beta or rc suffix. Default dispatch builds
  unsigned artifacts only. Configure reviewers for the release environment
  before enabling the draft option. That option uploads a prerelease draft
  and compares all three downloads. Inspect any failed draft manually.
  Replace preview warnings and review signing before a public release.
  Local YAML and PowerShell parsing passed. Hosted execution is pending.
- Formatting and strict Clippy passed. 83/85 tests passed. Rerun the two
  daemon process tests in an interactive desktop session before tagging.
  VM installation, upgrade and removal, dependency review and the deferred
  two-hour run remain open.

### Dependency review, 2026-12-24

- Recorded 317 Windows dependency versions and declared licences. Generated
  notices on PowerShell 5.1 and 7. A separate inventory missing one entry
  was rejected. Compared the notice text with the portable ZIP and verified
  the existing MSI and ZIP checksums.
- Added inventory verification to Windows CI and a lockfile audit to the
  manual release workflow. Both YAML files parsed locally. Hosted checks
  and the RustSec audit remain unverified. See [the review procedure](packaging.md#reviewing-dependency-changes).

### Local release review

Reviewed `a65ce0e` on 2026-12-24. Cargo-audit 0.23.0 checked 649 locked
dependencies against 1,689 RustSec advisories at `6c06395c4`. No known
vulnerabilities reported. All eight warnings concern maintenance. None
offers a patched version. No advisories were suppressed.

| Crate | RustSec ID | Exposure and follow-up |
|---|---|---|
| chrono 0.4.46 | 2026-0543 | Runtime across the workspace and Slint. Evaluate jiff against local-day, DST, retention and historical rollup behavior before migrating. Track Slint separately. |
| chrono-tz 0.10.4 | 2026-0555 | Development dependency for zone fixtures. Review test coverage and zone data with the chrono migration. |
| pin-utils 0.1.1 | 2026-0441 | Build tooling through spin_on in slint-build and slint-macros. Recheck upstream changes on Slint updates. |
| bincode 2.0.1 | 2025-0141 | Via typed-index-collections outside the Windows package graph. Recheck its feature selection on updates. |
| ttf-parser 0.25.1 | 2026-0192 | Via owned_ttf_parser outside the Windows package graph. Monitor upstream font stack replacement. |
| zbus_names 4.3.5, zvariant 5.15.1, zvariant_derive 5.15.1 | 2026-0371, 2026-0370, 2026-0372 | D-Bus dependencies outside the Windows package graph. Monitor upstream adoption of zbus 6. |

Recheck before tagging and explicitly review continued runtime maintenance
risk. No timekeeping changes in this pass. Formatting, strict Clippy and
85/85 tests passed with desktop access. Three additional runs of the daemon
process suite passed. Both previously failing cases require a working
Windows session window. No intermittent failure reproduced with that access.

**Distribution review**

- Regenerated all 317 notices on PowerShell 5.1 and 7. Checked dpi and
  unicode-ident compound terms, option-ext source link and MPL text. Added
  the nested tracing-core spin MIT notice. The fontdb test font is outside
  the payload. Preserved the Inter 4.001 embedded 2016 credit alongside
  the bundled 2020 OFL notice. Its header specifies no reserved font name.
- Settings includes AboutSlint. Check reachability in the final build
  as described in [packaging](packaging.md). The
  shared clock SVG entered at e45e972 and generates ten icon sizes from
  16 to 256 px. Verify native runtime redistribution rights and signing
  before distributing binaries.
- Built unsigned VM fixtures from an isolated source archive with a local
  0.1.0 to 0.1.1 version change. Only nine workspace versions changed in
  the copy's lockfile. Both MSI/ZIP pairs passed payload and SHA-256 checks.
  The upgrade preflight confirmed distinct product and package codes and
  a shared upgrade code. No installation performed. See the ICE follow-up
  below. Complete the [VM worksheet](vm-verification.md) before beta.
  The two-hour performance run remains deferred.

**Public repository gates**

- All advertised origin tips (main, feature-daemon and pull/1/head) were
  reachable locally. Scanned 75 commits and 486 distinct file contents
  across local refs, including commit messages, for common credential and
  personal path patterns. No matches. This cannot rule out every secret.
  Expanded ignores for database variants, logs, dumps and signing material.
- Existing metadata exposed a personal name and email. The maintainer
  subsequently accepted that attribution. See R9 for the final checks.
- Pinned checkout and artifact actions to the observed v4 commits. Updated
  the audit tool and added manifest and tag checks before draft creation.
  Parsed both workflows and validated the checksum step locally. Hosted
  execution, release environment reviewers, tag protection and authenticated
  draft verification remain open. Keep draft dispatch off until approved.

### Windows Installer validation · 2026-12-24

The SDK 10.0.26100.0 x86 MsiVal2 package provided the validator, EvalCom2
and darice.cub. Used a local registration-free manifest on a copy of the
validator to load the adjacent COM DLL. Windows Installer service access
was needed for validation. No Chrono installation or system COM registration.

Both original fixtures had 72 ICE03 missing column rules, two ICE64 missing
directory cleanup errors and two ICE60 missing executable languages. Added
standard column constraints, empty-folder removal on uninstall and language
1033 matching both version resources. Removed the unused configurable
feature directory. Rebuilt from isolated payloads and reran full validation.

Both corrected MSIs passed twice with zero errors and seven ICE91 warnings
each. These correspond to the seven per-user files. The package rejects
ALLUSERS and intentionally targets only the installing user. See
[Microsoft ICE91](https://learn.microsoft.com/en-us/windows/win32/msi/ice91).
No rules suppressed. Verified both embedded cabinets, portable ZIPs and
upgrade identity. Use only the corrected local fixtures with these MSI hashes.

| Version | SHA-256 |
|---|---|
| 0.1.0 | `140e45d0c537db4790959f94ce3ad285b226a133d8f5cb14e1c703ff300094f1` |
| 0.1.1 | `01306ede0d1cb35b3956f3026bfb445b5197588011f08983125a952da1e33918` |

Live checks remain pending. No disposable Windows guest or install media
located on the Windows Home host. Check that unrelated files in the shared
Programs folder survive removal, in addition to the VM worksheet scenarios.

### Desktop and portable checks · 2026-12-24

- Opened the extracted 0.1.1 dashboard with a fresh explicit database path.
  Closing before consent left the database absent. Selected close modes via
  isolated settings and sent normal window close requests. Close dashboard
  let the tracker continue to its 12-second limit. Minimize left the window
  iconic with tracking disabled. Quit Chrono stopped the tracker after about
  three seconds and exited. SQLite integrity and foreign keys passed before
  removing the disposable tracking database.
- Opened two portable copies in paths with spaces and confirmed the database
  arguments followed each copy. Moving Data preserved the light preference.
  Added a temporary directory probe for pre-existing read-only Data folders.
  Verified rejection with write access denied, then restored access and
  verified launch and probe cleanup in a path containing a space and `!`.
  This checks directory creation. Individual files can still be locked.
- Repacked both fixture ZIPs with the updated launcher. The ICE-validated
  MSIs retain the hashes above. Both payload comparisons and upgrade
  preflight passed. Repeat portable checks on a second account in the VM.
- Windows CI now exercises actual packaging on pull requests. The verifier
  checks column rule coverage, executable metadata and empty-directory-only
  removal. Ran the CLI and packaging build offline in an isolated source
  copy. Parsed the workflow scripts and checked matching and mismatched
  preview tags locally. Uploads now select only the matching version.
  GitHub-hosted runs and release approval settings remain unverified.

### Pre-merge review · 2026-12-24

- Built the demo offline from a fresh source archive. Verified the generated
  demo shortcut, opened and closed the dashboard and confirmed the synthetic
  database hash was unchanged. Checked local documentation links and anchors.
- Scanned all 78 commits and 509 blobs reachable before this review commit,
  including all advertised remote tips. No matching secrets, private paths
  or data filenames found. Author metadata still exposes a name and email.
  GitHub reported private visibility and main as the default branch. A
  private vulnerability reporting lookup returned 404 while private.
- RustSec database bc59f0e1 covered 1,691 advisories. The 649 locked
  dependencies had no reported vulnerabilities and the same eight
  unmaintained warnings documented above.
- The older local binaries contained absolute source paths. Keep earlier
  fixtures private. Remapped build paths for the distribution build and
  confirmed the package check rejected the original binaries. Both rebuilt
  executables passed. Verified the payloads, hashes, synthetic dashboard and
  a two-second isolated tracker run. The rebuilt 0.1.0 MSI passed ICE with
  the seven expected per-user warnings. No installation performed.
- Completion remains open for the installer lifecycle, physical displays,
  theme and scaling coverage, sustained performance, rights and signing,
  hosted checks and external beta feedback. The two-hour run stays deferred.

### First hosted Windows verification · 2026-12-24

The [Windows job](https://github.com/aviral2208/Chrono/actions/runs/51598509055/job/159481142368)
passed on main at `62f6ac7` in 29m22s. It checked formatting, strict Clippy,
workspace tests, the release CLI, dashboard and daemon builds, dependency
notices, MSI and portable ZIP contents and checksums.

The runner warned that checkout targeted Node.js 20. Updated both workflows
to pinned Node.js 24 actions for checkout and artifact transfer. The manual
release workflow, approval settings and live installer tests remain pending.

### Source publication review · 2026-12-25

- All advertised GitHub tips were reachable locally at review time. Scanned
  81 commits and 527 distinct file contents through `0d9173f`, including
  filenames, commit messages and tracked files. No matching credentials,
  local user paths or private data files surfaced. The two demo PNGs had
  only colour and resolution metadata. Pattern checks can miss sensitive
  content. The maintainer accepted the existing author and committer
  attribution on 2026-12-25. No history changes were made.
- Reviewed the closed PR and all three Actions logs. No releases or hosted
  artifacts were listed. Recheck the logs immediately before publication
  because [Actions history becomes public](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility).
  The Windows probe now leaves window titles empty. No storage migration.
- The repository is private. [GitHub private vulnerability reporting](https://docs.github.com/en/code-security/security-advisories/working-with-repository-security-advisories/configuring-private-vulnerability-reporting-for-a-repository)
  requires a public repository. Follow [SECURITY.md](../SECURITY.md) in
  the meantime. Workflow permissions default to read, with PR approval
  disabled for Actions. Main had no branch protection and no release
  environment was configured. Review protections before accepting external
  changes and configure release approvals before any draft dispatch.
- All nine crates inherit MIT OR Apache-2.0. Compared the root texts with
  [SPDX MIT](https://spdx.org/licenses/MIT.html) and [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0.txt).
  Restored the standard Apache appendix placeholder. The bundled OFL
  matches [Google Fonts Inter](https://github.com/google/fonts/blob/main/ofl/inter/OFL.txt).
  Asset origins are documented below. The maintainer confirmed the
  licence and Aviral Varma credit. Visibility changes require separate approval.
- Regenerated notices for all 317 Windows package versions and checked
  source URL coverage, notice references and both supplemental MIT texts
  against the upstream revisions in [packaging](packaging.md). RustSec
  reported no known vulnerabilities and the same eight maintenance
  warnings. Recheck native redistribution rights separately before shipping.

### Logo and screenshot provenance

- **[Clock logo](../crates/chrono.svg).** The original development session
  shows Codex writing the SVG directly for Chrono from geometric shapes.
  The violet C, clock hands and mint dot are defined inline. No external
  image was imported. The SVG remains identical to the file in e45e972.
- **[Home](images/home.png).** The 1366×768 light-mode image matches the
  original Windows client-area capture `target/home-light.png` by SHA-256.
  The R6 capture record identifies the seeded Home view at 100% scale.
- **[Overview](images/overview.png).** The 3840×2160 dark-mode image matches
  `target/r6-1-0-3840-2160.rgba.png` by SHA-256. Its decoded pixels also
  match the original raw Slint RGBA snapshot at simulated 200% scale.
- Both PNGs are unchanged since a65ce0e. Both show the offline demo with
  synthetic activity. The [demo generator](../crates/cli/src/demo.rs)
  draws the example app icons from colour values and pixel masks. The
  app names identify examples and do not imply endorsement. The original
  capture files are local review evidence and are excluded from Git.

### Publisher and privacy review · 2026-12-25

- Aviral Varma confirmed the MIT OR Apache-2.0 choice and publisher
  credit. Verified the Windows company and copyright fields in both
  packaged executables, MSI author and manufacturer, packaged MIT text
  and portable README. The unsigned MSI passed ICE with the seven expected
  per-user warnings. No installation or signing was performed.
- Before this change, the scan covered 84 commits, 538 distinct file
  contents, all advertised GitHub tips, the closed pull request and three
  hosted CI logs. No matching credentials or personal paths surfaced.
  Git identities matched the approved attribution. No releases or hosted
  artifacts were listed. Repeat the scan after any further changes and
  immediately before making the repository public.
### README walkthrough

The [28-second tour](../README.md#watch-the-demo) uses synthetic R6 captures
of Home, Overview, Apps, Activity, appearance, widget and privacy settings.
Captions and an animated pointer illustrate the navigation. The inline GIF
and silent MP4 show the same sequence at different resolutions. No desktop
recording, personal database, application download or audio is included.
Keep the isolated demo build instructions in the development guide.

### Local prepublication review · 2026-12-26

- Reviewed the branches without deleting additional refs. Seven local tips
  are outside main's ancestry. Keep them until their changes are compared.
  The only tracked TODO found concerns the documented GPU limitation.
- Before this update, 86 reachable commits and 554 distinct blobs passed
  local checks for selected credential formats, Windows profile paths and
  private file extensions. Sampled walkthrough frames and inspected GIF
  and MP4 metadata. No personal details surfaced. Repeat with current
  remote refs and hosted logs immediately before opening the repository.
- Cached RustSec data reported no known vulnerabilities. The eight
  unmaintained crates were bincode, chrono, chrono-tz, pin-utils,
  ttf-parser, zbus_names, zvariant and zvariant_derive. Only chrono and
  pin-utils appear in the 317-entry Windows inventory, which includes
  build dependencies. Refresh advisories online before launch.
- Reviewed opt-in HKCU startup, collector shutdown and the tracker lock
  and schema checks around history clearing. A new isolated 400-day
  synthetic database passed integrity and foreign-key checks.
- Packaging rejected stale publisher resources. Rebuilding the two crates
  as described in [packaging](packaging.md) restored Aviral Varma in both
  executables. The unsigned 0.1.0 MSI and ZIP passed payload and checksum
  checks. ICE found only seven expected per-user ICE91 warnings. No install.
- Windows CI requests read access. Release drafting uses a manual tag
  dispatch and a separate write job in the release environment. Verify
  hosted approvals, native redistribution rights and installer lifecycle
  before distribution. Keep [beta notes](beta.md) in draft and defer live
  download links until verified assets exist. The two-hour run stays deferred.

### Private GitHub review · 2026-12-26

- Refreshed RustSec to bc59f0e1a. Cargo audited 649 locked dependencies
  against 1,691 advisories. No known vulnerabilities surfaced. The same
  eight maintenance warnings remain open.
- The private default branch was main at ca0ab81. The only other advertised
  branch, feature-daemon at 227dc04, and the merged PR #1 head are ancestors
  of that commit. No remote tags or releases were listed. Keep the seven
  divergent local branches private. Each has unmatched patches.
- All four hosted runs succeeded, most recently
  [Windows on ca0ab81](https://github.com/aviral2208/Chrono/actions/runs/51668782571).
  Scanned 7,671 log lines and the PR title and body for common token and
  personal path patterns. No matches, review comments, issue comments,
  commit comments, hosted artifacts or Actions caches surfaced. Repeat
  after the next push. Local changes still need hosted CI and a visual
  check of the walkthrough on GitHub.
- One admin had access. The default workflow token is read-only and
  cannot approve PRs. No repository Actions secrets or variables were
  listed. Workflows pin actions by SHA, but GitHub does not enforce this.
  No branch protection, rulesets or environments were configured. Before
  accepting external changes, protect main against deletion and force
  pushes and require the Windows verify job. Configure the release
  environment with reviewed tag restrictions and an approval gate before
  dispatching a draft. Naming the environment in YAML alone is insufficient.
- Proposed About text for the empty description is “Local screen time,
  app activity and resource monitoring for Windows x64, built with Rust
  and Slint.” Suggested topics include `windows`, `rust`, `slint`, `sqlite`,
  `screen-time` and `resource-monitor`. Use the synthetic Home view for
  the social preview. Review the crop before saving.
- The installed Visual Studio Build Tools 2026 Redist.txt points to the
  [Microsoft distribution list](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution).
  It does not establish the builder's licence. Confirm the applicable
  build and static runtime distribution rights for the actual release
  builder before shipping binaries. Source publication is independent.

### Distribution and update preparation

Private main reached b3ae061. [Windows CI](https://github.com/aviral2208/Chrono/actions/runs/51981991414)
passed and the 1,926 log lines had no matches in the follow-up privacy scan.
The redundant remote branch was removed. Main requires verify, blocks deletion
and force pushes, and Actions requires SHA pins. The release environment accepts
v* tags. Required reviewers were unavailable under the private plan. Keep
draft dispatch manual and review the tag and commit before using it.

Settings → About offers anonymous GitHub checks on demand or once per day
on dashboard startup with opt-in. Stable excludes prereleases. Beta includes
stable, beta and rc tags. Publish each upgrade with a higher numeric package
version, even between beta tags. Keep the asset names generated by the
packaging script. Verify the notification and both browser links against a
real public release when available. Private repositories have no anonymous feed.
Installation and the two-hour performance run remain deferred.

### Local beta materials · 2026-12-28

- Prepared [release copy](beta.md), [social preview](images/social-preview.png)
  using the project logo and illustrative activity, structured issue forms,
  community guidelines, support instructions, roadmap and Dependabot configuration.
- The [maintainer script](github-stats.md) captured aggregate traffic in
  ignored local storage. Its README block is staged in documentation only.
  Verify actual links after publishing. Avoid exposing private stats files.
- Before external distribution confirm runtime rights, review the package
  README and workflow draft wording (both mark builds as internal), and
  regenerate packages and hashes after any edits. Keep the first public
  release marked as a beta. Verify hosted CI for the actual release commit.

### Beta dependency review

The refreshed audit flagged RUSTSEC-2026-0724 in zbus 5.19.0 outside the
Windows dependency tree. Updated zbus and zbus_macros to 5.19.1. Replaced
yanked field-offset 0.3.6 with 0.3.8, the only Windows inventory change.
Both licence texts remain present under MIT OR Apache-2.0. The revised
lockfile passed the audit with eight existing maintenance warnings.

### Publication candidate

The new lockfile addresses RUSTSEC-2026-0740 and RUSTSEC-2026-0741.
The Windows inventory is unchanged. Both shipped executables import Windows
system DLLs without a separate Rust or Visual C++ runtime installation.
The [Build Tools terms](https://visualstudio.microsoft.com/license-terms/vs2026-ga-diagnostic-buildtools/)
limit the standalone exception to qualifying third-party C++ dependencies.
The final beta used a clean Visual Studio Community 2026 build with the
x64 MSVC 14.52.37025 toolchain. Source distribution excludes the compiled runtime.

The manual installer workflow accepts the trusted checksum file hash for
the private beta draft targeting the selected commit. It runs only on a disposable hosted
Windows runner. The older package uses the same payload with a different
MSI product identity. This checks installer mechanics only. Standard-user
prompts, sign-in, physical displays, two accounts and real historical
upgrades still need separate testing. Do not run it on the development PC.

The first hosted install exposed MSI error 2228 during AppSearch. Windows
Installer queried the missing Signature table even for a registry search.
The generator now authors the empty table and package verification exercises
the same query. The draft download job needs write-level release access to
read unpublished assets. It never checks out or runs code. A separate job
with read-only permissions verifies the manifest and runs the MSI checks.

### First beta · 2026-12-30

Published [v0.1.0-beta.1](https://github.com/aviral2208/Chrono/releases/tag/v0.1.0-beta.1)
inside the private repository at 7466d60. Downloaded the MSI, portable ZIP
and checksum manifest with contributor access and matched their SHA-256
hashes against the tested build. The [hosted installer check](https://github.com/aviral2208/Chrono/actions/runs/52775143082)
passed installation, simulated upgrade, downgrade rejection, repair, startup
protection, removal and reinstall. The manual draft workflow targets the
first draft only. Update its release selector before testing another beta.

The prepublication review included Git history, PR refs, release files,
media metadata and hosted logs. Retain approved author and publisher credit.

### Public launch

Made Chrono public with private vulnerability reporting, secret scanning
and push protection enabled. Confirmed branch protection on main. GitHub
reported zero open secret alerts at launch.

Verified all three README download links without authentication. SHA-256
hashes matched GitHub and the local release files. The public releases API
returned the first beta as a prerelease for the Beta channel. Stable users
should not receive this preview. See [traffic and badges](github-stats.md)
and the [social preview](images/social-preview.png).
