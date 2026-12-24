# Chrono

**Screen time and resource monitoring for Windows x64.** Chrono shows which apps
had your attention, which stayed visible, and how much CPU and memory they used.
A native Rust and Slint dashboard reads your history from a local SQLite database.

[Try the demo](#try-the-demo) · [Tracking and privacy](#tracking-and-privacy) · [Build guide](docs/development.md) · [Release status](docs/windows-release.md)

![Chrono Home in light mode showing synthetic daily activity](docs/images/home.png)

> **Development preview.** The Windows packages are unsigned. Clean-machine
> installation, upgrade and removal tests are pending. For a first look, use
> the demo with synthetic data.

## Try the demo

From the repository root on Windows x64, use PowerShell 5.1 or 7 with stable
Rust (MSVC), Visual Studio C++ Build Tools and a Windows SDK.

```powershell
.\scripts\build-local.ps1
```

Open **Chrono Demo** in the generated **Chrono-local** folder. It includes
400 days of synthetic history, uses a fixed review date, and disables tracking
and history deletion. The separate **Chrono** shortcut opens your normal profile.

## Explore your day

| View | What you can do | Shortcut |
|---|---|---|
| Home | Choose and arrange the charts you want to see first | `Ctrl+0` |
| Overview | Compare hours, days, weeks, months or years | `Ctrl+1` |
| Apps | Search with `/`, sort by usage and inspect an app's history | `Ctrl+2` |
| Activity | Pick a date and see which apps were visible together | `Ctrl+3` |
| Settings | Choose a theme, adjust motion and configure the tracker and widget | `Ctrl+,` |

Press `Ctrl+K` for quick actions. For a compact view, keep the desktop widget
above other windows or place it near the wallpaper.

![Weekly Overview with synthetic data in dark mode](docs/images/overview.png)

**How to read the numbers.** If two apps are visible side by side for ten
minutes, each can receive ten visible minutes. Only the foreground app
receives focused time. Chrono uses focused time for screen time. Battery
use is estimated, shared memory can appear in multiple processes, and GPU
usage is unavailable. See [measurement limits](docs/development.md#known-limitations).

## Tracking and privacy

On the first normal launch, choose **Start tracking** to run the collector
now and on future dashboard launches, or **Continue without tracking** to
browse existing history. Change this in **Settings → Tracker**. Starting
with Windows is a separate opt-in.

- Pause or stop tracking from the system tray. Closing the dashboard can
  leave the tracker and widget running.
- Find your database in **Settings → Data & privacy**. It contains app
  names, executable paths, icons and usage measurements.
- To clear recorded history, stop tracking and choose **Clear history**.
  Preferences and logs remain. See [privacy and data removal](PRIVACY.md).

## Windows packages

| Build | How to open it | Where history lives |
|---|---|---|
| Local demo | **Chrono Demo** shortcut | Synthetic database in `Chrono-local` |
| Local desktop | **Chrono** shortcut | Your Windows profile |
| Portable ZIP | Extract everything to a writable folder and open `Chrono.cmd` | `Data` inside the extracted folder |
| MSI preview | Test only in a [disposable Windows VM](docs/vm-verification.md) | The guest user's profile |

**Portable users should always open `Chrono.cmd`.** Starting the EXE directly
uses your normal profile. Keep both executables together and share only the
original packaged ZIP. A used portable folder can contain personal history.
Keep local development builds and shortcuts private because they can include
absolute paths from your computer.

## Development and support

- [Build, CLI and troubleshooting](docs/development.md) · [Performance measurements](docs/perf.md)
- [Packaging and upgrades](docs/packaging.md) · [Release checklist](docs/windows-release.md) · [Changelog](CHANGELOG.md)
- [Contributing](CONTRIBUTING.md) · [Reporting security issues privately](SECURITY.md)

For bug reports, reproduce the problem in the demo where possible. Leave out
databases, raw logs, personal paths and screenshots of real activity.

## License

Copyright © 2026 Aviral Varma, publisher of Chrono.

You may use the original Chrono code, clock logo and demo screenshots under
either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
Built with [Slint](https://slint.dev/) and
[Inter](crates/app/ui/fonts/README.md). Third-party components retain their
own terms. See the notices included in each package.
