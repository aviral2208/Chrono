# Chrono · Desktop prototype

Overview and Apps share the date toolbar and a read-only worker snapshot.
App rows open a detail drawer. Keep native chrome and single-writer boundaries.

## Navigation and wireframes

A 232 px sidebar collapses to 56 below 1000. Open ring and wordmark above
Quick actions (Ctrl K), Home, Overview, Apps and Activity. Freshness and Settings sit at
the foot. Theme belongs in Settings and the palette. Center the content at
a maximum 1248 px. Use scroll when space runs out.

| Area | Layout |
| --- | --- |
| Toolbar | Overview · Hour through Year · previous / local range / next · Today |
| Joined strip | Screen time and previous delta with sparkline / Daily average / Top app with icon / Estimated battery |
| Main | Focused bars with average and optional All states stack ∣ Top apps with icon, thin share bar, duration and percent |
| Lower | Weighted CPU and memory trends, GPU availability ∣ three factual highlights |
| Apps | Search and sort virtual rows, open App Detail as a slide-over from any app row |
| Activity | Rolling year heatmap and day timeline with measured bucket precision |
| Settings | Application, Tracker, Widget, Data & privacy, About |

Screen time counts focused seconds. Use the same unfiltered denominator for
shares and the KPI. Exclude future buckets and missing observations from
the observed average, include genuine zeroes. Show a baseline tick for gaps.
The series legend filters only the stack. Explain concurrent app-seconds
beside it. Preserve weighted metrics and break resource lines across gaps.

## Theme and components

Inter with tabular figures at 12/13/14/16/20/28, regular and semibold.
Use 4/8/12/16/24/32 spacing, 24 page inset, 16 panel inset, radii 6/10/14
and hairline separators. Separate canvas, panel and floating tones in each
theme. Theme owns colours and sizes. Body contrast target 4.5, graphics 3.
Reserve violet for focus, active controls and share bars. Teal, amber and
slate appear in state breakdowns with labelled keys and separated segments.
Use neutral black (#101010) and charcoal surfaces in dark mode. Light mode
uses vivid violet (#5531F5) for focused time. Keep value geometry fixed
during hover. Fade hints over 120 ms and ease controls and rows over 160 ms.
On period changes, retain the previous snapshot until the new one arrives,
then fade and shift the result by 8 px over 200 ms. Earlier and later ranges
move in opposite directions. Changes in granularity enter vertically.
Chrono animations default to on independently of Windows. Appearance can
disable them for this session. The application never changes OS settings.
Slint 1.19.1 resets its motion preference on activation. Recheck the pinned
context adapter and Winit focus hook on Slint upgrades.

Components include NavItem, Button, segmented toolbar, KPI strip, Sparkline,
Bucket, Legend, AppRow, Resource, Highlights, Tooltip, Skeleton and Toast.
Use focus rings, keyboard traversal, accessible labels and visible empty
and failure guidance. Keep the chart as the single dominant visual.
## Keyboard

| Keys | Action |
| --- | --- |
| Ctrl+0 | Home |
| Ctrl+1 through Ctrl+3 | Overview, Apps, Activity |
| Ctrl+K | Open Quick actions for navigation, app search, periods, themes and animations |
| Ctrl+, | Open Settings |
| Ctrl+Left / Ctrl+Right | Switch Settings tabs |
| 1 through 5 | Hour, Day, Week, Month, Year |
| Left / Right, T | Previous / next period, today |
| /, ? | Focus Apps search, show shortcuts |
| Tab / Shift+Tab, arrows, Enter / Space | Traverse controls, move within lists and charts, activate |
| Esc | Dismiss top overlay or panel and restore focus |

Preserve text editing and local arrow navigation. Settings is reachable by
Tab or Ctrl+,. Keep focus visible when virtual rows scroll.

## Desktop review build

Run the [synthetic preview](development.md#chrono-desktop-preview) with `--demo --db <fixture>`. A fixed
clock and an offline label keep the historical fixture separate from live
tracking. Ctrl+K opens Quick actions. Press / to search Apps by name or executable path. Enter opens the first
match and Esc closes the drawer. Sort by a column, then activate it again
to reverse the order. Missing values sort last. The list virtualizes rows
and requests icons on demand. Activity uses a rolling local calendar with separate styles for absent days
and observed days without focus. Selecting a date loads only that day's rows
after caching the heatmap. Ten-minute columns preserve state totals at narrow
widths. Hourly data is never subdivided. Hovering shows the interval and state
durations. Live freshness and palette search remain future work.

## Data contract and decisions for review

- Use storage's default_db_path unless --db is supplied. Development always
  specifies an isolated file under .scratch. Isolate preferences
  too. Never include local paths or usage in screenshots or timing logs.
- One std worker owns Reader. Use Window ranges, one snapshot spanning both
  periods, compare, series, rank, detail, heatmap and timeline. Keep explicit
  local zone, reference instant, week start and half-open UTC bounds. Fetch
  Reader::icon lazily for visible rows, falling back to monograms.
- Preserve sums and counts through aggregation. Missing CPU, memory and GPU
  show Unavailable or a dash and gaps in lines. Keep apps missing a sort
  value at the end. Estimated battery allocates observed discharge by CPU
  share in mWh. Schema 4 has no coverage flag. Propose a dash for ambiguous
  zero energy with an explanation, including suppression of misleading deltas.
- Compare SQLite data_version on one read-only connection. Read the newest
  retained minute on changes and report its age independently of the selected
  period. Display actual daemon state separately. An offline daemon does not
  rule out an active CLI writer. Demo mode disables control messages.
- Default to five minutes of inactivity. Settings applies idle and minute
  retention preferences on managed launch or a controlled restart. Confirm
  reductions before applying. The active tracker reports its current values.

## Module boundaries

Overview composes ScreenTime, DailyAverage, Leader, Battery, TopApps,
Resources and Highlights from crates/app/ui/modules.slint. The page owns
layout, navigation and hover state. Modules accept presentation values and
emit actions. Plot and Trend share the same theme. Modules do not open
connections or start timers. Home opens first. Customize lets you pin or remove modules, drag
rows or use the arrows, and cycle widths and periods. Done returns to Home.
The grid preserves order and starts a new row when height changes or a card
cannot fit. Wide modules have a minimum width of half a row.

The worker saves edits beside the selected database in
`<database>.home.toml` (version 1). An unreadable or incompatible layout
is preserved and changes stay in memory. Reset restores the default pins.
Home shares one report per period. Invalidate reports, selected range,
app list and calendar on commits or local clock boundaries. Follow the
current period and preserve historical selections. Show committed data
only. In demo mode use the review clock even when the system date changes.

## Settings and widget

Application preferences and the managed widget persist in
`<database>.settings.toml`. The dashboard and widget share one process and
the same daily snapshot. By default closing the dashboard leaves an enabled widget running.
Use the widget arrow to reopen Chrono and × to disable the widget.

The welcome screen offers tracking or read-only use. An explicit Start
enables Track on app launch for this database. Stop clears it. Starting
with Windows remains a separate opt-in. An existing daemon keeps its own
lifecycle. Demo mode disables management. If the tracker disappears the
dashboard reports the loss and offers a user-initiated start.

Settings and the tray address the matching Windows session and canonical
database. Opening Chrono again restores the existing dashboard. Restart
waits for the worker to exit cleanly, then restores idle timeout, retention, background
tracking and manual pause. Session lock, sleep and disconnect remain
independent. A stale sign-in registration requires explicit tray review.
Closing with a widget enabled clears dashboard models and analytics
caches. Quit Chrono asks the matching daemon to flush and exits the UI.

Wallpaper mode uses a normal bottom-of-stack tool window. Once per second
it checks for visible maximized windows and foreground fullscreen windows on its monitor, skipping minimized
and cloaked windows. This is independent of Explorer's wallpaper surface.
Always on top uses the topmost window band. Position is the upper left in
physical pixels across the virtual desktop. Negative coordinates are valid.
Cycle displays, edit coordinates or drag by the title. Lock dragging keeps
explicit moves available. Constrain position to a monitor work area and
skip shell-cloaked widgets on other desktops.

Application stores manual or system theme, motion, initial page, normal
window bounds and maximization, and close action. Minimize keeps the
dashboard available. Quit Chrono also stops the tracker and widget.
Data & privacy reports database and WAL bytes. Deletion needs two clicks,
a stopped tracker, the writer lock and a current schema. Clear all usage,
app and pending rollup records in one transaction. Keep logs and preferences.
About identifies the build, project and dependencies.

Choose screen time, CPU or memory and toggle chart and secondary line
independently. The preview shares the widget component. The
`--widget` command activates the same widget, with optional `--on-top`.
When started alone it leaves the dashboard hidden until requested.

## Performance and verification

Keep Slint state on the event loop. Send owned view models through
slint::invoke_from_event_loop. Coalesce work and reject obsolete replies.
Build vector paths on the worker, keyed by view, period, anchor, size,
app and data revision. Limit trend series to about 200 points with weighted
merges. Keep calendar cells and timeline precision independent of line limits.
Virtualize 1,000+ apps and patch only changed model rows.

Target near-zero static CPU. Check for changes about every five seconds
while visible, accounting for calendar rollover. Skip dashboard database checks on hide or
minimize and refresh on restore. An enabled widget checks daily data every
30 seconds while the dashboard is hidden. Validate native event delivery and
Window visibility/minimization on Windows. Compare default and software
release builds on identical seeded data, size and DPI. Record actual backend,
cold launch to first populated frame, working set and idle CPU over equal
intervals in perf.md before selection. Verify zero hidden refreshes.

Check keyboard-only use, reduced motion, both palettes, 100/150/200% DPI,
restored bounds, console-free release, icon and version resources. Verify
live updates only with approved isolated inputs. No personal DB, startup
changes, sustained daemon measurements or tracing.

## Publication

Use the [Slint royalty-free desktop licence](https://www.slint.dev/agreements/slint-royalty-free-license.pdf)
with a conspicuous official badge on the public download page. Retain
notices and identify Slint separately from the project's MIT OR Apache-2.0
code. Include Inter's licence and icon credits.
