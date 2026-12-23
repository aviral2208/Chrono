# Chrono Windows VM verification

Use only a disposable Windows x64 VM. Do not run an MSI on the development
profile. Start with a clean snapshot, a standard account and no developer
toolchain. Record the OS build, architecture, runtime baseline, source
revision, both versions and hashes. Keep machine names and raw logs private.

1. On the build host, run the [upgrade preflight](packaging.md#verification-and-remaining-release-gates)
   and Windows Installer ICE validation on both packages. Record each ICE
   finding and its disposition. Stop for unresolved errors.
2. Copy only the packages and manifests into the guest. Compare
   `Get-FileHash -Algorithm SHA256` with the trusted build-host hashes.
   Disconnect shared folders. Take a snapshot before installation.
3. Use the interactive installer. For private diagnostics in the guest,
   run `msiexec.exe /i "path-to-package.msi" /L*v "%TEMP%\chrono-install.log"`
   from Command Prompt. Use a different log per operation. Record the
   installer result and any reboot request. Never bypass Windows protection.
4. Take a second snapshot after setting preferences and recording disposable
   activity. Restore it between destructive scenarios. Keep an independent
   clean snapshot for portable and second-account checks.

| Scenario | Expected evidence | Result / issue |
|---|---|---|
| Install older build | No admin prompt, one current-user shortcut and product, no tracking before consent | Pending |
| Launch and sign in | Both binaries work without extra runtimes, one opted-in tracker after sign-in | Pending |
| Record baseline | Note theme, Home layout, a completed day's totals and database location privately | Pending |
| Upgrade while open | Record file-in-use behavior, cancel and reopen intact old build | Pending |
| Upgrade after tray exit | One new product, matching HKCU Software\Chrono InstallVersion, settings, history and startup retained | Pending |
| Downgrade | Older installer blocked, newer build still launches | Pending |
| Rollback | Confirm an induced failure after removal restores the old product and data. Record the failure point | Pending |
| Repair | Restore a missing installed binary and shortcut without resetting preferences | Pending |
| Remove with startup on | Matching Screentime Run value blocks removal and explains recovery | Pending |
| Remove with startup off | No binaries, shortcut, registration, marker or matching Run value. Unrelated Run entry survives a separate trial | Pending |
| Reinstall | History and preferences return. Explicit clearing removes only disposable history | Pending |
| Portable | Check spaces, moved Data, read-only media and missing daemon. No fallback to normal history | Pending |
| Second account | No first-user startup, shortcut or activity visible through the app | Pending |

For each failure record the build, reproduction with synthetic data, impact
and retest result. Block beta for data loss, unintended tracking, broken
upgrades or removal, or an unresolved installer security issue. Revert the
guest after testing. Never share used Data folders or verbose installer logs.
