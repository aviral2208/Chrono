# Chrono

Chrono is a Windows x64 desktop app for understanding where your screen time goes.
It records activity locally and shows which apps had focus, which stayed visible
and how much CPU and memory they used.

**Development preview** · Windows x64 only. The local packages are unsigned.
Clean-machine installation, upgrade and removal tests are still pending.
See the [release checklist](docs/windows-release.md).

![Chrono Home in light mode with synthetic daily activity](docs/images/home.png)

## Try the demo

On Windows x64, install stable Rust with the MSVC toolchain, Visual Studio C++
Build Tools and a Windows SDK. From the repository root in PowerShell 5.1 or later, run

```powershell
.\scripts\build-local.ps1
```

Open **Chrono Demo** in the generated **Chrono-local** folder. It shows 400 days
of synthetic history on a fixed date. Use this shortcut for presentations.
The separate **Chrono** shortcut opens your personal profile.

For a quick tour, compare two weeks in **Overview**, select an app in **Apps**,
then find its sessions in **Activity**. The demo uses a fixed date and disables
tracking and history deletion.

## Start tracking

Open **Chrono** and choose **Start tracking** to start the collector now and
on future dashboard launches. **Continue without tracking** lets you browse
existing history. Change this choice in **Settings → Tracker**. Starting
with Windows is a separate opt-in.

Chrono stores app names, executable paths, icons and usage locally. Use
**Settings → Data & privacy** to find your database. Read the
[privacy guide](PRIVACY.md) before sharing a screenshot or moving your data.

## Explore your day

- Customize **Home** to keep the charts you use most.
- Open **Overview** to compare periods from an hour to a year.
- Select an app in **Apps** to inspect its history. **Activity** shows when you used it.
- Press **Ctrl+K** for quick actions or **Ctrl+,** for settings.
- Use the tray to pause or stop tracking. Closing the dashboard can leave tracking active.

![Weekly Overview with synthetic data in dark mode](docs/images/overview.png)

Focused time counts the foreground app. Several apps can be visible at once,
so their visible times can add up to more than elapsed time. Battery use is
estimated. GPU usage is unavailable. Window shapes and shared memory can
affect visibility and memory estimates.

## Installation and support

| Build | How to open it | Where history lives |
|---|---|---|
| Local demo | **Chrono Demo** shortcut | Synthetic database in `Chrono-local` |
| Local desktop | **Chrono** shortcut | Your Windows profile |
| Portable ZIP | Extract everything to a writable folder and open `Chrono.cmd` | `Data` inside the extracted folder |
| MSI preview | Test only in a [disposable Windows VM](docs/vm-verification.md) | The guest user's profile |

Launching the portable EXE directly uses your normal profile. Keep both
executables together. If the tracker is offline, check that both are present
and review **Settings → Tracker**. See [packaging and upgrades](docs/packaging.md).

- [Privacy and deleting data](PRIVACY.md) · [Security reporting](SECURITY.md)
- [Build, CLI and troubleshooting](docs/development.md) · [Performance](docs/perf.md)
- [Contributing](CONTRIBUTING.md) · [Changes](CHANGELOG.md)

Built with [Slint](https://slint.dev/). Project code is available under
[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). Third-party components
have their own terms. See the notices included in each package.
