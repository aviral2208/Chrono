# Chrono

[![Windows CI](https://github.com/aviral2208/Chrono/actions/workflows/windows.yml/badge.svg?branch=main)](https://github.com/aviral2208/Chrono/actions/workflows/windows.yml)
[![Release v0.1.0-beta.1](docs/images/beta.svg)](https://github.com/aviral2208/Chrono/releases/tag/v0.1.0-beta.1)
[![Asset downloads](https://img.shields.io/github/downloads/aviral2208/Chrono/total?label=asset%20downloads)](https://github.com/aviral2208/Chrono/releases)
[![MIT or Apache-2.0](docs/images/license.svg)](#license)

**Screen time and resource monitoring for Windows x64.** Chrono shows which apps
had your attention, which stayed visible, and how much CPU and memory they used.
A native Rust and Slint dashboard reads your history from a local SQLite database.

[![Download Windows x64 installer (MSI)](docs/images/installer.svg)](https://github.com/aviral2208/Chrono/releases/download/v0.1.0-beta.1/Chrono-0.1.0-windows-x64.msi)
[![Download portable ZIP](docs/images/portable.svg)](https://github.com/aviral2208/Chrono/releases/download/v0.1.0-beta.1/Chrono-0.1.0-windows-x64-portable.zip)

[SHA-256 checksums](https://github.com/aviral2208/Chrono/releases/download/v0.1.0-beta.1/SHA256SUMS.txt) · [Setup](#get-chrono) · [Privacy](PRIVACY.md) · [Help](SUPPORT.md) · [Roadmap](ROADMAP.md)

## Watch the demo

![Chrono walkthrough showing daily screen time, weekly comparisons, app resource use, activity, themes, the desktop widget and local storage](docs/media/chrono.gif)

[Download the full-resolution MP4](docs/media/chrono.mp4?raw=true) · 28 seconds · Silent, with captions and synthetic activity

## Get Chrono

**Windows x64 beta.** Both packages run without Rust or Visual Studio.
The beta is unsigned. Back up your data before upgrading and compare the
file hash with `SHA256SUMS.txt`. See the [release notes](https://github.com/aviral2208/Chrono/releases/tag/v0.1.0-beta.1).

| [Windows installer (MSI)](https://github.com/aviral2208/Chrono/releases/download/v0.1.0-beta.1/Chrono-0.1.0-windows-x64.msi) | [Portable ZIP](https://github.com/aviral2208/Chrono/releases/download/v0.1.0-beta.1/Chrono-0.1.0-windows-x64-portable.zip) |
|---|---|
| Installs for your Windows account and adds a Start menu shortcut. | Extract to a writable folder and start **Chrono.cmd**. |
| History stays in your Windows profile. | History travels with the **Data** folder. |

**Settings → About** can check public GitHub releases manually or once
per day on launch. Automatic checks are off by default. Choose Stable or
Beta and open downloads in your browser. See [updates and removal](SUPPORT.md#how-do-i-update).

## Build on Windows

The packaged MSI and portable ZIP include the compiled application. Users
of those packages do not need Rust, Cargo or Visual Studio.

The repository ZIP contains source code. To run Chrono today, use Windows
x64 with PowerShell 5.1 or 7, stable Rust (MSVC), Visual Studio C++ Build
Tools and a Windows SDK. Extract the source or clone the repository, then
run this command in PowerShell from the folder containing `Cargo.toml`.

```powershell
.\scripts\build-local.ps1
```

Open **Chrono** in the generated **Chrono-local** folder. Choose **Start
tracking** to record your activity. Allow about a minute for the first
measurements to appear. To explore the interface without recording anything,
watch the walkthrough above.

See the [development guide](docs/development.md) for troubleshooting and
the [Windows package guide](#windows-packages) for preview builds.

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
| Local desktop | **Chrono** shortcut | Your Windows profile |
| Portable ZIP | Extract everything to a writable folder and open `Chrono.cmd` | `Data` inside the extracted folder |
| MSI beta | Open **Chrono** from the Start menu | Your Windows profile |

**Portable users should always open `Chrono.cmd`.** Starting the EXE directly
uses your normal profile. Keep both executables together and share only the
original packaged ZIP. A used portable folder can contain personal history.
Keep local development builds and shortcuts private because they can include
absolute paths from your computer.

## Development and support

- [Build, CLI and troubleshooting](docs/development.md) · [Performance measurements](docs/perf.md)
- [Packaging and upgrades](docs/packaging.md) · [Release checklist](docs/windows-release.md) · [Changelog](CHANGELOG.md)
- [Contributing](CONTRIBUTING.md) · [Community guidelines](CODE_OF_CONDUCT.md) · [Reporting security issues privately](SECURITY.md)

For bug reports, reproduce the problem with synthetic data where possible. Leave out
databases, raw logs, personal paths and screenshots of real activity.

## License

Copyright © 2026 Aviral Varma, publisher of Chrono.

You may use the original Chrono code, clock logo, screenshots and walkthrough under
either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
Built with [Slint](https://slint.dev/) and
[Inter](crates/app/ui/fonts/README.md). Third-party components retain their
own terms. See the notices included in each package.
