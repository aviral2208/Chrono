# Chrono for Windows x64 · beta draft

Proposed tag `v0.1.0-beta.1` for numeric package version `0.1.0`. No tag
or release has been created. The current builds are unsigned internal
previews. Keep them private until redistribution and lifecycle checks pass.
Use a higher numeric package version for any subsequent distributed upgrade.

## Release notes for review

Chrono brings focused screen time, app visibility, CPU and memory trends
into one Windows dashboard. Browse daily activity, compare weeks, rearrange
Home or keep a compact widget on your desktop. Tracking is optional and
activity stays in a local database.

Choose the **Windows x64 MSI** for a Start menu shortcut or the **portable
ZIP** to keep history with the extracted files. Open the ZIP edition with
`Chrono.cmd`. Check **Settings → About** for updates. Select Beta to see
future previews. Downloads open in your browser.

This beta is unsigned. Clean-machine setup, upgrades and removal have not
been verified. Keep backups. See [support](../SUPPORT.md) for help.

## What to try

1. Open Chrono and choose **Start tracking**. Switch between two apps,
   then keep both visible side by side. After the first minute, compare
   focused and visible time in Apps. Both apps can be visible at once.
2. Pause tracking in the tray and resume it. Check the Activity timeline
   after the next update. Closing the dashboard can leave tracking active.
3. Rearrange Home, change the theme and reopen the dashboard. Check that
   the layout remains readable with your usual display scaling.

Battery estimates are approximate, shared memory can count toward multiple
apps and GPU usage is unavailable. See the [walkthrough](../README.md#watch-the-demo).

## Setup and removal for internal testers

Use a [disposable Windows VM](vm-verification.md) for MSI tests. Uninstall
from Windows Settings → Apps and check that history and preferences survive.
For a portable test, extract the entire ZIP to a new writable folder and
launch `Chrono.cmd`. If history looks empty, check **Settings → Data &
privacy** for the database location. Opening the EXE directly selects the
normal profile. Disable sign-in startup, exit the tray and close the widget
and dashboard before moving or removing a portable folder. Preserve its
`Data` folder if you want to keep your history.

## Feedback

- Which build, Windows version, screen resolution and scaling did you use?
- Could you tell when tracking was active, paused or stopped?
- Which measurement or control was confusing? What did you expect instead?
- Did your settings and history survive reopening or upgrading?

Use the [bug report form](https://github.com/aviral2208/Chrono/issues/new?template=bug.yml) for
reproducible problems. Share synthetic examples only. Omit personal paths,
raw logs, databases and used ZIP folders. Report vulnerabilities through
the [private process](../SECURITY.md).
