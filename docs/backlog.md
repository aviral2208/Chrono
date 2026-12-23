# Deferred work

See [the audit](audit-phase1.md) for evidence and scope.

- D2 — R4 records the first known local writer zone, warns on changes and
  defers local rollups and pruning while away. Legacy records have no zone
  provenance. Rebuilding in a different zone and detecting changed rules
  under an unchanged zone identifier remain deferred.
- D8 — R4 splits short hours at offset changes and persists their spans.
  Lord Howe's 30-minute transitions reconcile before and after pruning.
  Existing pre-v5 aggregates retain their original assumed durations.
  Historical sub-minute transitions and skipped dates are outside the
  minute-based contract.
- I1 — Fit live rows to available terminal height and handle resize.
- A6 automated coverage for D4, D5, C2 and icon freshness is recorded in
  [the audit](audit-phase1.md). Investigate sustained growth in nonzero
  fractional balances or uncommitted retries if observed. Preserve credit.
- Measure sustained tracker CPU, working set and syscall rates on Windows
  before Stage B. Recheck timings against real desktop workloads.
