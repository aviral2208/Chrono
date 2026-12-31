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

## Download links and badges

The README uses local SVGs for the release and licence badges. When shipping
another version, update the release tag, numeric filenames and badge text
together. Compare the links with GitHub's asset URLs and check the hashes
after downloading.

The Shields counter in the README includes checksum downloads and repeated
requests. It can lag behind GitHub. Use the script above for package-only
statistics.
