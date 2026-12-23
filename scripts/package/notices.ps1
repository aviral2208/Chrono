# Run from the workspace root. Include build tools conservatively.
param(
    [Parameter(Mandatory)][string]$Destination,
    [string]$CandidateInventory
)
$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-msvc'
$meta = cargo metadata --locked --format-version 1 --filter-platform $target
if ($LASTEXITCODE) { throw 'Could not read package metadata' }
$packages = ($meta | ConvertFrom-Json).packages
$tree = cargo tree --locked --target $target -p screentime-app -p screentime-daemon --edges normal,build --prefix none --format '{p}'
if ($LASTEXITCODE) { throw 'Could not resolve Windows dependency tree' }
$ids = @{}
foreach ($line in $tree) {
    if (!$line.Trim()) { continue }
    if ($line -notmatch '^([^ ]+) v([^ ]+)') { throw "Unexpected package entry $line" }
    $ids["$($Matches[1]) $($Matches[2])"] = $true
}
$notice = [Text.StringBuilder]::new()
[void]$notice.AppendLine(@"
Chrono for Windows - third-party software
The project licences apply only to original Chrono code. Each dependency retains
its own terms. This inventory also includes build-time dependencies.
Slint uses the Royalty-free Desktop, Mobile, and Web Applications License 2.0.
Inter by The Inter Project Authors is bundled under the SIL OFL in Inter-OFL.txt.
Font metadata: Copyright 2016 The Inter Project Authors (https://github.com/rsms/inter)
The embedded Inter fonts use static weights 400/600 and tabular digits.
SQLite is bundled through libsqlite3-sys (https://sqlite.org/copyright.html).
For option-ext (MPL-2.0), obtain the unmodified source at the versioned
crates.io download link below. Each crate has a corresponding source link.
For crates offering Apache-2.0 without a bundled text, see LICENSE-APACHE.txt.
"@)
$shared = @{}
$inventory = [Collections.Generic.List[string]]::new()
$index = 0
foreach ($p in ($packages | Sort-Object name,version)) {
    $key = "$($p.name) $($p.version)"
    if (!$ids.ContainsKey($key)) { continue }
    $ids.Remove($key)
    if (!$p.source -and $p.name -like 'screentime-*') { continue }
    if (!$p.license -or $p.source -notlike 'registry+*crates.io*') { throw "Review source or licence for $key" }
    $inventory.Add("$key | $($p.license)")
    $index++
    $dir = Split-Path $p.manifest_path
    $files = @([IO.Directory]::GetFiles($dir) | Where-Object {
        [IO.Path]::GetFileName($_) -match '^(licen[cs]e|notice|copying|unlicense|copyright)([._-]|$)'
    } | Sort-Object)
    if ($p.name -eq 'tracing-core') {
        $files += Join-Path $dir 'src/spin/LICENSE'
    } elseif ($p.license -like '*LicenseRef-Slint*') {
        $files = @(Join-Path $dir 'LICENSES/LicenseRef-Slint-Royalty-free-2.0.md')
    } elseif ($key -in 'taffy 0.15.1','rspolib 0.1.2') {
        $files = @(Join-Path $PSScriptRoot "$($p.name)-LICENSE.txt")
    } elseif ($key -eq 'clipboard-win 5.5.0') {
        $boost = $packages | Where-Object name -eq 'error-code' | Select-Object -First 1
        $files = @(Join-Path (Split-Path $boost.manifest_path) LICENSE)
    }
    if (!$files.Count -and $p.license -notin 'Apache-2.0','MIT OR Apache-2.0') { throw "Missing text for $key" }
    [void]$notice.AppendLine("`n$key   |   $($p.license)")
    [void]$notice.AppendLine("https://crates.io/api/v1/crates/$($p.name)/$($p.version)/download")
    foreach ($file in $files) {
        $body = [IO.File]::ReadAllText($file).Trim()
        if (!$body) { throw "Empty licence in $key" }
        if (!$shared.ContainsKey($body)) {
            $shared[$body] = $shared.Count + 1
            [void]$notice.AppendLine("Text $($shared[$body])`n$body")
        } else {
            [void]$notice.AppendLine("See text $($shared[$body]) above.")
        }
    }
}
if ($ids.Count) { throw "Missing metadata for $($ids.Keys)" }
$inventory.Sort([StringComparer]::Ordinal)
if ($CandidateInventory) {
    [IO.File]::WriteAllLines($CandidateInventory, $inventory)
}
$baseline = [IO.File]::ReadAllLines("$PSScriptRoot/windows-dependencies.txt")
$changes = @(Compare-Object $baseline $inventory -CaseSensitive)
if ($changes.Count) {
    foreach ($change in $changes) {
        Write-Host "$($change.SideIndicator) $($change.InputObject)"
    }
    throw 'Windows dependency inventory changed. Review the differences in docs/packaging.md before packaging.'
}
[IO.File]::WriteAllText($Destination,$notice.ToString(),[Text.UTF8Encoding]::new($true))
Write-Host "Indexed $index third-party package versions."
