# Privacy in Chrono

Tracking records app names, executable paths, icons, activity and resource
measurements in a local SQLite database. Paths can include your Windows
username. Chrono can continue tracking with the dashboard closed. Use the
tray to pause or stop it. Starting with Windows is optional.

The Windows tracker uses foreground status, window position and visibility
to classify activity. It does not read window titles. App names and paths
can still reveal what you were working on. The plain SQLite database has
no application-level encryption. Protect it like other personal files.

**Settings > Data & privacy** shows the active database location. The normal
profile uses local application data. The portable launcher uses the extracted
folder's Data directory. Anyone you give that used folder to may see your
history. Share the original ZIP or use the synthetic demo for presentations.

Stop tracking and choose **Clear history** before uninstalling if you want to
remove recorded history. Preferences, logs and any copies you made remain.
Uninstalling retains user data. Clearing history does not securely erase storage.

Keep databases, logs, exports and performance traces out of bug reports.
Reproduce issues with demo data and review screenshots for identifying details.

## Optional update checks

In **Settings → About**, you can check manually or enable a daily check
on dashboard launch. Automatic checks are off by default. The dashboard
requests public release metadata from api.github.com over HTTPS. GitHub
receives ordinary connection information such as your IP address and
a generic Chrono user agent. Chrono compares versions locally and sends
no database contents, device ID or usage statistics. The tracker does
not check for updates. Demo and bounded diagnostic runs disable this feature.

The channel, daily preference, last attempt time and skipped version are
stored beside the database in a separate `.updates.toml` file. Opening
release notes or downloading a package uses your browser and its privacy
settings. GitHub counts release downloads and repository visits separately.
