# 0001 — Analytics inputs and new measurements

Accepted for A5. A storage reader owns a SQLite connection. A caller obtains a
consistent range snapshot and passes owned values to pure analytics. Core
defines the shared row and executable identity. Analytics takes an explicit
zone and reference instant. A future GUI worker owns the reader and sends
results to the UI. No SQLite handles cross that boundary.

Use half-open UTC ranges. Retained minutes supersede derived data for their
local days. Older hours survive pruning and retain more detail than daily
totals. Never add overlapping levels. Expose coarse resolution and reject
requests that would silently split a retained aggregate. Use focus for screen
time. Keep sums and sample counts through every merge, omit unavailable
samples and divide once. Only estimated energy is additive in mWh.

Keep the fixed, indexed columns for the existing hot metrics. They let a single
scan compute a dashboard without per-metric joins. Adding another fixed column
would require touching every rollup and serializer. For future optional numeric
metrics, first benchmark a separate table keyed by app, interval, resolution
and metric ID. A registry would bind stable IDs and units to probe traits and
one aggregation policy (sum, or sum and count). A producer emits observations
at its configured cadence. A shared accumulator merges them by key and a
single storage adapter handles rollup and pruning alongside usage. Analytics
reads only requested IDs. This costs extra rows and index writes, so measure
query latency, database growth and idle cost before adopting it. Test unequal
counts, missing values, retries and retention for each policy. Events and
sensitive strings need separate privacy and retention decisions.

Icons are optional app metadata, fetched separately. No metric registry or
schema rewrite is required for A5.

Test boundaries include real file-backed SQLite readers against writers,
pure analytics with explicit clocks and raw rows, the seed command against
disposable databases, and fake plus Windows icon probes. Fakes cannot prove
Windows handle cleanup. Synthetic benchmarks exclude real desktop overhead.
