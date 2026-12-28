# Chrono support

Chrono is a Windows x64 preview. See the [build guide](README.md#build-on-windows)
for the current source build. GitHub's **Source code** archives contain source
files. Only explicitly labelled MSI and portable ZIP release assets are runnable
packages. The current unsigned previews have no verified installation lifecycle.

## Why is the dashboard empty?

Choose **Settings → Tracker** to start or resume tracking. Allow about a minute
for activity to appear. Check the date and **Settings → Data & privacy** for
the active database path. If you use a portable copy, launch `Chrono.cmd` from
a fully extracted, writable folder. Running the EXE directly uses your normal
profile. Closing the dashboard can leave the tracker and widget active.

## How do I update?

In **Settings → About**, choose **Check for updates**. Stable shows regular
releases. Beta also includes preview releases. Daily checks are optional and
run on dashboard startup. **Remind later** dismisses a prompt until a future
check. A manual check can show a skipped version again. Checks need public
GitHub releases and can fail while the project is private or you are offline.

**Download** opens your browser. Read the release notes, compare the downloaded
file's SHA-256 with the published checksum and stop if they differ. Exit the
tray, dashboard and widget before updating. Keep a private backup of your data.

- **MSI** — run the newer installer. The database is separate from the program.
- **Portable** — extract the new archive to a fresh folder, copy the old
  `Data` folder there and open `Chrono.cmd`. Disable Windows startup before
  changing paths. Keep your old copy until you confirm the new one works.
- **Source** — update the checkout and rebuild using the development guide.

## How do I remove Chrono?

Disable sign-in startup first. To remove tracked history, stop the tracker
and choose **Clear history** before removing the program. Exit the tray and
close the dashboard and widget. For an installed copy use Windows Settings →
Apps. For a portable copy, save any history you want to keep before deleting
the extracted folder. Read [Privacy](PRIVACY.md) for data retention details.

## Still stuck?

Use the [issue forms](https://github.com/aviral2208/Chrono/issues/new/choose).
Include your Windows build, Chrono version and steps with synthetic data.
Never attach a used portable folder, personal history or unredacted paths.
Follow [SECURITY.md](SECURITY.md) for vulnerabilities.
