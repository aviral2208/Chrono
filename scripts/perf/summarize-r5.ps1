#requires -Version 5.1
param(
    [Parameter(Mandatory)][string]$Directory,
    [ValidateRange(0,259200)][double]$FromSeconds = 0,
    [ValidateRange(1,259260)][double]$ToSeconds = 259260
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($ToSeconds -le $FromSeconds) { throw 'End must be later than start.' }
$meta = Get-Content -LiteralPath "$Directory/run.json" -Raw | ConvertFrom-Json
if (!(Test-Path -LiteralPath "$Directory/finished.json")) { Write-Warning 'Incomplete run. Provisional samples only.' }
$groups = @{}
function Add-Observation($row, $role, $cpu, $ws, $privateBytes, $handles, $threads) {
    $label = "$role/$($row.State)/AC=$($row.AC)"
    if (!$groups.ContainsKey($label)) {
        $groups[$label] = @{
            time=0.0; cpu=0.0; resident=0.0; samples=[Collections.Generic.List[double]]::new()
            startPrivate=$privateBytes; startHandles=$handles; threads=0
        }
    }
    $g = $groups[$label]
    $g.time += [double]$row.Seconds
    $g.cpu += $cpu
    $g.resident += $ws * [double]$row.Seconds
    $g.samples.Add($ws)
    $g.privateDelta = $privateBytes - $g.startPrivate
    $g.handleDelta = $handles - $g.startHandles
    $g.threads = [Math]::Max([int]$g.threads,[int]$threads)
}
$pair = $meta.daemon -and $meta.view -ne 'None'
$pending = $null
$excluded = 0
Import-Csv -LiteralPath "$Directory/samples.csv" | ForEach-Object {
    # Never prorate process counters across an operator action or checkpoint.
    $end = [double]$_.Elapsed
    if ($end -gt $ToSeconds -or $end - [double]$_.Seconds -lt $FromSeconds) { return }
    if ($_.State -notin 'Idle','Active' -or $_.AC -notin '0','1') { $excluded++; return }
    Add-Observation $_ $_.Role ([double]$_.CpuSeconds) ([double]$_.WorkingMiB) ([double]$_.PrivateMiB) ([int]$_.Handles) ([int]$_.Threads)
    if ($pair -and $_.Role -eq 'daemon') { $pending = $_ }
    elseif ($pair -and $null -ne $pending -and $pending.Elapsed -eq $_.Elapsed) {
        Add-Observation $_ combined ([double]$pending.CpuSeconds + [double]$_.CpuSeconds) `
            ([double]$pending.WorkingMiB + [double]$_.WorkingMiB) ([double]$pending.PrivateMiB + [double]$_.PrivateMiB) `
            ([int]$pending.Handles + [int]$_.Handles) ([int]$pending.Threads + [int]$_.Threads)
        $pending = $null
    }
}
if ($excluded) { Write-Warning "Excluded $excluded process rows. Inspect gaps, transitions and unknown states." }
if (!$groups.Count) { Write-Warning 'No complete valid intervals in this selection.' }
foreach ($label in ($groups.Keys | Sort-Object)) {
    $g = $groups[$label]
    $g.samples.Sort()
    [pscustomobject]@{
        Group=$label
        Samples=$g.samples.Count
        Seconds=[Math]::Round($g.time,2)
        MachineCPU=[Math]::Round(100*$g.cpu/($meta.cores*$g.time),4)
        MeanMiB=[Math]::Round($g.resident/$g.time,2)
        P95MiB=[Math]::Round($g.samples[[Math]::Ceiling($g.samples.Count*0.95)-1],2)
        PeakMiB=[Math]::Round($g.samples[-1],2)
        PrivateDeltaMiB=[Math]::Round($g.privateDelta,2)
        HandleDelta=$g.handleDelta
        MaxThreads=$g.threads
    }
}
