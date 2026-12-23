# Contributing to Chrono

Start with the [demo](README.md#try-the-demo) and [development guide](docs/development.md).
Use an isolated database for experiments. Keep SQL in storage, platform probes
in probe and analytics independent of I/O. See the [analytics](docs/adr/0001-analytics.md)
and [daemon](docs/adr/0002-daemon.md) decisions.

Run these checks in an interactive Windows desktop session.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Describe the user-visible change and checks performed in your pull request.
For UI changes, include synthetic screenshots. Keep local databases, logs,
traces, packages and build output out of commits. Follow the
[security policy](SECURITY.md) for sensitive reports.
