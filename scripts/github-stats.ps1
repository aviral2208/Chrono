#requires -Version 5.1
# Maintainer-only. Read GitHub aggregates, never local Chrono data.
$ErrorActionPreference = 'Stop'
$repo = 'repos/aviral2208/Chrono'
function Read-ChronoMetric([string]$Path) {
    $json = gh api --method GET "$repo$Path"
    if ($LASTEXITCODE) { throw "GitHub request failed for $Path. Check gh auth and repository access." }
    $json | ConvertFrom-Json
}

$info = Read-ChronoMetric ''
$views = Read-ChronoMetric '/traffic/views'
$clones = Read-ChronoMetric '/traffic/clones'
$assets = @(
    for ($page = 1; ; $page++) {
        $batch = @(Read-ChronoMetric "/releases?per_page=100&page=$page")
        foreach ($release in $batch) {
            if ($release.draft) { continue }
            foreach ($file in $release.assets) {
                if ($file.name -notmatch '^Chrono-\d+\.\d+\.\d+-windows-x64(\.msi|-portable\.zip)$') { continue }
                [pscustomobject]@{
                    tag = $release.tag_name
                    id = $file.id
                    name = $file.name
                    downloads = $file.download_count
                }
            }
        }
        if ($batch.Count -lt 100) { break }
    }
)
$now = [DateTime]::UtcNow
$summary = [ordered]@{
    capturedUtc = $now.ToString('o')
    stars = $info.stargazers_count
    forks = $info.forks_count
    views14d = $views.count
    visitors14d = $views.uniques
    clones14d = $clones.count
    cloners14d = $clones.uniques
    packageDownloads = [long](($assets | Measure-Object -Property downloads -Sum).Sum)
}
$directory = Join-Path $PSScriptRoot '../.scratch/github-stats'
[void][System.IO.Directory]::CreateDirectory($directory)
$path = Join-Path $directory ($now.ToString('yyyy-MM-dd') + '.json')
[ordered]@{
    summary = $summary
    dailyViews = @($views.views)
    dailyClones = @($clones.clones)
    packages = $assets
} | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $path -Encoding UTF8
[pscustomobject]$summary | Format-List
$assets | Format-Table tag, name, downloads
Write-Host "Saved $path"
