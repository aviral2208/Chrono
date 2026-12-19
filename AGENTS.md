## Agent skills

### Issue tracker

Issues are tracked locally in Markdown under `.scratch/`.
See `docs/agents/issue-tracker.md`.

### Triage labels

Use the five default triage labels.
See `docs/agents/triage-labels.md`.

### Domain docs

This project uses a single-context domain layout.
See `docs/agents/domain.md`.

## Analytics

Read [ADR 0001](docs/adr/0001-analytics.md) for snapshot and metric boundaries.
Keep SQL in storage, platform icon extraction in probe and analytics free of I/O.
Run demo and benchmark commands only against isolated files. See
[performance measurements](docs/perf.md) and [deferred items](docs/backlog.md).

## Daemon

Read [ADR 0002](docs/adr/0002-daemon.md). Keep native callbacks responsive,
the SQLite writer on the collector worker and icon decoding off that thread.
Use isolated database paths and bound diagnostic runs with --run-for.
See [daemon verification](docs/verification-daemon.md) before live testing.

## Prototype workflow

Prioritize completing the prototype. Strict TDD and red/green demonstrations
are optional. Defer new error-detection, regression and edge-case tests until
the prototype is complete unless explicitly requested. Preserve existing
tests and continue the agreed manual verification. After each commit and
before finishing a task, run cargo fmt --all -- --check, cargo clippy
--workspace --all-targets -- -D warnings and cargo test --workspace.
