# Contributing to Chrono

Follow the [code of conduct](CODE_OF_CONDUCT.md). By contributing original
work you agree to offer it under MIT OR Apache-2.0, matching the project.
Identify third-party material and include its applicable terms.

Start with the [walkthrough](README.md#watch-the-demo) and [development guide](docs/development.md).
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

For dependency changes, follow the [inventory review](docs/packaging.md#reviewing-dependency-changes).
For packaging changes, run `.\scripts\package-windows.ps1` and inspect the
checksums. Windows CI builds the CLI and validates the MSI and ZIP locally
on the runner. It does not install Chrono or upload packages. Run ICE and
record [disposable VM results](docs/vm-verification.md) separately.
