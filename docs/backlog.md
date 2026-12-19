# Deferred work

See [the audit](audit-phase1.md) for evidence and scope.

- D2 — Persist the rollup zone and warn on changes. Rebuilding after a zone
  change remains deferred. A5 reads assume the original writer zone.
- D8 — Non-hour DST shifts can overlap hour boundaries. Cover fractional
  transitions before claiming support for those zones.
- I1 — Fit live rows to available terminal height and handle resize.
- A6 automated coverage for D4, D5, C2 and icon freshness is recorded in
  [the audit](audit-phase1.md). Investigate sustained growth in nonzero
  fractional balances or uncommitted retries if observed. Preserve credit.
- Measure sustained tracker CPU, working set and syscall rates on Windows
  before Stage B. Recheck timings against real desktop workloads.
