# Self-contained sampler smoke test. No tracker or real database required.
$ErrorActionPreference = 'Stop'
$base = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
try {
    [IO.File]::WriteAllBytes("$base.db", [byte[]]::new(512))
    [IO.File]::WriteAllBytes("$base.db-wal", [byte[]]::new(128))
    $result = . "$PSScriptRoot/measure.ps1" -TrackerPid $PID -DurationMinutes 0.01 -DatabasePath "$base.db" -CsvPath "$base.csv"
    if ((Get-NormalizedCpu 1 2 4) -ne 12.5) { throw "Wrong CPU normalization" }
    if ($result.Samples -ne 1 -or $result.LastDatabaseBytes -ne 512 -or
        $result.PeakWalBytes -ne 128 -or $result.PeakShmBytes -ne 0) { throw "Wrong sample sizes" }
    $record = Import-Csv -LiteralPath "$base.csv"
    if ([int]$record.DatabaseBytes -ne 512 -or [double]$record.WorkingSetMiB -le 0) { throw "Bad CSV" }
    Write-Output "Sampler checks passed"
} finally {
    Remove-Item -LiteralPath "$base.csv", "$base.db", "$base.db-wal" -ErrorAction SilentlyContinue
}
