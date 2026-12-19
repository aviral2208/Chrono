# Stage G · Windows desktop prototype

Plan for review. No schema change, daemon control channel or new usage writer.

## Navigation and wireframes

Use the native title bar. The left sidebar holds Overview, Apps, App Detail
and Activity in shortcut order, then Settings and data freshness at the foot.
Detail is a page. Open it from a row or return to the selected app via the
sidebar. Without a selection, show a prompt to choose an app from Apps.
Share the period and local calendar anchor across usage views. Today returns
to the current period. Activity uses its own day picker.

| View | Top to bottom, with adjacent regions separated by a vertical bar |
| --- | --- |
| Overview | Hour / Day / Week / Month / Year · previous / date / next · Today → Screen time / Top app / Avg CPU / Estimated battery → state bars by bucket and legend → app share donut ∣ Top apps |
| Apps | Period controls → search → sortable Screen time, CPU, Memory, Estimated energy → virtual rows with icon, name and values → select for detail |
| App Detail | Icon, name, path and period → screen time share and state breakdown → CPU and memory trends with point tooltips → GPU availability → Estimated battery and method popover |
| Activity | Rolling 365 local dates with month and weekday guides → screen time intensity key → selected day opens Timeline |
| Timeline | Previous / day picker / next → local time axis → app lanes with state totals per bucket → hover or focus for interval, app, state and duration |
| Settings | Appearance (System, Light, Dark, reduce motion, Monday/Sunday) → Tracking guidance → Data (path, open folder, CSV/JSON for selected period, hidden apps) → About (version, licences, credits, estimation method) |

The donut shows concentration at a glance while the adjacent list supplies
exact values. Use accent tones, direct labels and a neutral remainder. Reserve
state colours for the thin four-state bars alongside icons, names, focused
duration and percentage. Shares use total focused seconds. No denominator
means no share. Show neutral previous-period deltas, comparing the current
leader with its own previous screen time. No percentage against zero.
State bars sum app-seconds and can exceed elapsed time. Label them accordingly.
Timeline uses separate state bands within each app lane. Minute and retained
hour totals cannot establish event order. Mark coarse intervals explicitly.

## Theme and components

All visual constants live in Theme, including dimensions passed to Rust.
Use an 8 px grid, 1 px border, 6/10/14 px radii, 16 px card padding and
24 px page padding. Minimum 900 × 600 logical pixels. Below 1000 collapse
to a labelled-on-hover icon rail. Wrap four KPIs into two pairs if needed.
Allow vertical scrolling. One primary chart per region, two chart types at most.

| Token | Dark | Light |
| --- | --- | --- |
| Canvas / surface / raised | #0E0F13 / #15171C / #1B1E25 | #F5F7FA / #FFFFFF / #EFF2F7 |
| Border / text / muted | #262A33 / #E7E9EE / #8A91A3 | #DCE0E8 / #161923 / #576176 |
| Accent and Focused / Visible / Hidden / Background | #998AFF / #41C7B1 / #EDB65A / #8192AA | #6349CF / #087D70 / #995D08 / #566880 |

Start in System with dark fallback. Bundle Inter regular and semibold with
OFL text. Verify equal-width digits in both renderers. Type sizes are
12/13/14/16/20/28 px. Use one recolourable monoline SVG family. Pair
colour with labels and values. Use surface changes and borders for depth.
Hover, view and chart entry use opacity or position, 120/160/200 ms ease-out,
zero under reduced motion. No loops, gradients or heavy shadows.

Shared controls include Card, Kpi, Chip, SegmentedControl, Tooltip, Toast,
EmptyState, Skeleton, AppIcon, CommandPalette, period controls, state legend,
error banner and shortcut overlay. Provide focus rings, accessible names,
hover, pressed and disabled styling. Show full clipped text and chart values
on hover and focus. Use static skeletons during initial load, retain content
during refresh, distinguish first run from empty dates and show actionable
missing, busy or unreadable database errors. Toast export outcomes.

## Keyboard

| Keys | Action |
| --- | --- |
| Ctrl+1 through Ctrl+4 | Overview, Apps, App Detail, Activity |
| Ctrl+K | Find views and apps, change period or theme |
| 1 through 5 | Hour, Day, Week, Month, Year |
| Left / Right, T | Previous / next period, today |
| /, ? | Focus Apps search, show shortcuts |
| Tab / Shift+Tab, arrows, Enter / Space | Traverse controls, move within lists and charts, activate |
| Esc | Dismiss top overlay or panel and restore focus |

Preserve text editing and local arrow navigation. Settings is reachable by
Tab and palette. Keep focus visible when virtual rows scroll.

## Data contract and decisions for review

- Use storage's default_db_path unless --db is supplied. Development always
  specifies an isolated seed-demo file under .scratch. Isolate preferences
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
- Add read-only change version and latest minute queries inside storage.
  Use the same connection across checks. Show last recorded minute age
  independent of selected dates. Propose “Tracking (inferred)” while recent,
  stale after three minutes from bucket start to allow minute completion
  and flush delay. Hint “Check the tray or start tracking.” No rows means
  unknown. Idle, paused, locked and stopped cannot be distinguished.
- Explain background control in the tray, retention at daemon launch and
  the collector's fixed five-minute idle default. No editable tracker
  settings without an approved shared mechanism. Keep versioned GUI TOML
  in local app data for appearance, week start, window bounds, last view,
  period and hidden apps. Hiding affects presentation only. Make clear that
  totals and selected-period exports still include hidden usage.

## Performance and verification

Keep Slint state on the event loop. Send owned view models through
slint::invoke_from_event_loop. Coalesce work and reject obsolete replies.
Build vector paths on the worker, keyed by view, period, anchor, size,
app and data revision. Limit trend series to about 200 points with weighted
merges. Keep calendar cells and timeline precision independent of line limits.
Virtualize 1,000+ apps and patch only changed model rows.

Target near-zero static CPU. Check for changes about every five seconds
while visible, accounting for calendar rollover. Stop timers on hide or
minimize and refresh on restore. Validate native event delivery and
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
