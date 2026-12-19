# Observe one existing process. Never start or stop the tracker here.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateRange(1, 2147483647)][int]$TrackerPid,
    [ValidateRange(0.01, 1440)][double]$DurationMinutes = 20,
    [ValidateRange(1, 60)][int]$IntervalSeconds = 5,
    [string]$DatabasePath,
    [string]$CsvPath
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-SampleFileSize([string]$FileName) {
    if (!$DatabasePath) { return $null }
    if (Test-Path -LiteralPath $FileName -PathType Leaf) {
        return (Get-Item -LiteralPath $FileName).Length
    }
    return 0
}

function Get-NormalizedCpu([double]$CpuSeconds, [double]$WallSeconds, [int]$Cores) {
    return 100 * $CpuSeconds / ($WallSeconds * $Cores)
}

if ($CsvPath -and (Test-Path -LiteralPath $CsvPath)) { throw "Select a new CSV file. Output exists." }
if ($DatabasePath -and !(Test-Path -LiteralPath $DatabasePath -PathType Leaf)) {
    throw "Database does not exist. Start tracking before measurement."
}
$target = Get-Process -Id $TrackerPid
$cores = [Environment]::ProcessorCount
$startCpu = $target.TotalProcessorTime.TotalSeconds
$previousCpu = $startCpu
$previousTime = 0.0
$initialPrivate = $target.PrivateMemorySize64
$duration = 60 * $DurationMinutes
$clock = [Diagnostics.Stopwatch]::StartNew()
$rows = [Collections.Generic.List[object]]::new()
do {
    $delay = [Math]::Min([double]$IntervalSeconds, $duration - $clock.Elapsed.TotalSeconds)
    if ($delay -gt 0) { Start-Sleep -Milliseconds ([int][Math]::Ceiling(1000 * $delay)) }
    $target.Refresh()
    if ($target.HasExited) { throw "Tracker exited before the measurement finished." }
    $cpu = $target.TotalProcessorTime.TotalSeconds
    $elapsed = $clock.Elapsed.TotalSeconds
    $rows.Add([pscustomobject]@{
        ElapsedSeconds = $elapsed
        CpuPercent = Get-NormalizedCpu ($cpu - $previousCpu) ($elapsed - $previousTime) $cores
        WorkingSetMiB = $target.WorkingSet64 / 1MB
        PrivateMiB = $target.PrivateMemorySize64 / 1MB
        Handles = $target.HandleCount
        Threads = $target.Threads.Count
        DatabaseBytes = Get-SampleFileSize $DatabasePath
        WalBytes = Get-SampleFileSize "$DatabasePath-wal"
        ShmBytes = Get-SampleFileSize "$DatabasePath-shm"
    })
    $previousCpu = $cpu
    $previousTime = $elapsed
} while ($elapsed -lt $duration)

if ($CsvPath) {
    $options = @{}
    if ($PSVersionTable.PSVersion.Major -lt 6) { $options.NoTypeInformation = $true }
    $rows | Export-Csv -LiteralPath $CsvPath -NoClobber -Encoding utf8 @options
}
$sorted = @($rows.WorkingSetMiB | Sort-Object)
[pscustomobject]@{
    Samples = $rows.Count
    Seconds = $elapsed
    LogicalProcessors = $cores
    AverageCpuPercent = Get-NormalizedCpu ($cpu - $startCpu) $elapsed $cores
    PeakIntervalCpuPercent = ($rows | Measure-Object CpuPercent -Maximum).Maximum
    AverageWorkingSetMiB = ($rows | Measure-Object WorkingSetMiB -Average).Average
    P95WorkingSetMiB = $sorted[[int][Math]::Ceiling(0.95 * $rows.Count) - 1]
    PeakSampledWorkingSetMiB = $sorted[-1]
    PrivateGrowthMiB = $rows[-1].PrivateMiB - $initialPrivate / 1MB
    PeakHandles = ($rows | Measure-Object Handles -Maximum).Maximum
    PeakThreads = ($rows | Measure-Object Threads -Maximum).Maximum
    LastDatabaseBytes = $rows[-1].DatabaseBytes
    PeakWalBytes = ($rows | Measure-Object WalBytes -Maximum).Maximum
    PeakShmBytes = ($rows | Measure-Object ShmBytes -Maximum).Maximum
}
