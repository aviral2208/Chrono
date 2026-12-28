# Maintainer traffic and downloads

Use a GitHub CLI login with access to Chrono's repository traffic. In PowerShell
run the following from the repository root.

```powershell
.\scripts\github-stats.ps1
```

The script only reads GitHub. It prints the rolling traffic totals, stars,
forks and download counts for published Chrono MSI and portable ZIP assets,
including prereleases. It saves daily traffic rows and cumulative asset counters
in `.scratch/github-stats/YYYY-MM-DD.json`. Keep those files private.
A second run on the same UTC date refreshes that day's snapshot.

Run weekly to preserve the [14-day traffic window](https://github.com/aviral2208/Chrono/graphs/traffic).
For overlapping dates, use the newest daily value for each date. Do not sum
rolling windows or unique visitors across days. Compare the same asset ID
between snapshots to measure new downloads. Replaced assets can reset counts.
Downloads include repeat requests and updates. They cannot measure installations
or active users. The script never reads a tracking database or starts Chrono.

## README block for the first published beta

After publishing, verify both asset links while signed out and replace the
preview notice with this block. Update the tag and numeric version together
for every release. The optional badges use Shields after publication.
The download badge counts all assets, including checksums. Use the statistics
script for MSI and portable ZIP counts only.

```markdown
[![Release](https://img.shields.io/github/v/release/aviral2208/Chrono?include_prereleases)](https://github.com/aviral2208/Chrono/releases)
[![Asset downloads](https://img.shields.io/github/downloads/aviral2208/Chrono/total?label=asset%20downloads)](https://github.com/aviral2208/Chrono/releases)

[**Release v0.1.0-beta.1**](https://github.com/aviral2208/Chrono/releases/tag/v0.1.0-beta.1)

[**↓ Windows installer**](https://github.com/aviral2208/Chrono/releases/download/v0.1.0-beta.1/Chrono-0.1.0-windows-x64.msi) ·
[**↓ Portable ZIP**](https://github.com/aviral2208/Chrono/releases/download/v0.1.0-beta.1/Chrono-0.1.0-windows-x64-portable.zip) ·
[SHA-256 checksums](https://github.com/aviral2208/Chrono/releases/download/v0.1.0-beta.1/SHA256SUMS.txt)
```
