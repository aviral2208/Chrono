#requires -Version 5.1
[CmdletBinding()]
param(
    [ValidateRange(5,259200)][int]$Seconds = 1800,
    [ValidateSet('None','Dashboard','Wallpaper','Topmost')][string]$View = 'None',
    [switch]$WithoutDaemon,
    [switch]$LargeHistory,
    [switch]$TrackBackground
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($WithoutDaemon -and ($View -eq 'None' -or $TrackBackground)) { throw 'Select a GUI workload without tracker flags.' }
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$dir = (New-Item -ItemType Directory -Path "$root/perf-results/r5-$([guid]::NewGuid().ToString('N'))").FullName
Write-Output $dir
$db = "$dir/run.db"
$bin = "$root/target/release"
if ($LargeHistory -or $WithoutDaemon) {
    $days = if ($LargeHistory) { 400 } else { 7 }
    & "$bin/screentime-cli.exe" seed-demo --db $db --days $days --seed 42 --at ([DateTimeOffset]::UtcNow.ToString('o'))
    if ($LASTEXITCODE) { throw 'Fixture failed' }
}
if (!('ChronoSample' -as [type])) {
    Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class ChronoSample {
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref long info);
    [DllImport("kernel32.dll")] static extern bool GetSystemPowerStatus([Out] byte[] status);
    [DllImport("kernel32.dll")] static extern bool QueryUnbiasedInterruptTime(out ulong ticks);
    public static double Idle() {
        long info = 8;
        return GetLastInputInfo(ref info) ? unchecked((uint)(Environment.TickCount - (int)(info >> 32))) / 1000.0 : -1;
    }
    public static int Power() {
        var status = new byte[12];
        return GetSystemPowerStatus(status) ? status[0] : 255;
    }
    public static double Awake() {
        ulong ticks;
        if (!QueryUnbiasedInterruptTime(out ticks)) throw new InvalidOperationException();
        return ticks / 1e7;
    }
}
"@
}
function Get-FileBytes($path) {
    $file = [IO.FileInfo]::new($path)
    if ($file.Exists) { return $file.Length }
    return 0
}
function Start-Subject($name, $flags) {
    $info = [Diagnostics.ProcessStartInfo]::new("$bin/screentime-$name.exe")
    $info.UseShellExecute = $false
    # .NET Framework lacks ArgumentList. Only the generated DB path can
    # contain spaces. All flags are fixed switches or validated integers.
    $info.Arguments = '--db "' + $db + '" ' + ($flags -join ' ')
    return [Diagnostics.Process]::Start($info)
}
$cores = [Environment]::ProcessorCount
$csvOptions = @{}
if ($PSVersionTable.PSVersion.Major -eq 5) { $csvOptions.NoTypeInformation = $true }
@{
    revision = git -C $root rev-parse HEAD
    dirty = [bool](git -C $root status --porcelain)
    seconds = $Seconds
    cores = $cores
    view = $View
    daemon = !$WithoutDaemon
    background = [bool]$TrackBackground
    large = [bool]$LargeHistory
    backend = $env:SLINT_BACKEND
    os = [Environment]::OSVersion.VersionString
    cpu = $env:PROCESSOR_IDENTIFIER
    initialBytes = Get-FileBytes $db
    utc = [datetime]::UtcNow.ToString('o')
} | ConvertTo-Json | Set-Content "$dir/run.json"
$subjects = [ordered]@{}
$previous = @{}
$launch = [Diagnostics.Stopwatch]::StartNew()
try {
    if (!$WithoutDaemon) {
        $flags = @('--managed','--run-for',($Seconds + 30))
        if ($TrackBackground) { $flags += '--track-background' }
        $subjects.daemon = Start-Subject daemon $flags
        while (!(Get-FileBytes $db)) {
            if ($subjects.daemon.HasExited -or $launch.Elapsed.TotalSeconds -gt 10) { throw 'Daemon startup failed' }
            Start-Sleep -Milliseconds 50
        }
    }
    if ($View -ne 'None') {
        $flags = @('--run-for',[Math]::Min(86400,$Seconds))
        if ($View -ne 'Dashboard') { $flags += '--widget' }
        if ($View -eq 'Topmost') { $flags += '--on-top' }
        $subjects.app = Start-Subject app $flags
    }
    foreach ($key in $subjects.Keys) { $previous[$key] = $subjects[$key].TotalProcessorTime.TotalSeconds }
    $idle = [ChronoSample]::Idle()
    $power = [ChronoSample]::Power()
    $awake = [ChronoSample]::Awake()
    $utc = [datetime]::UtcNow
    $last = 0
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds ([int](1000 * [Math]::Max(0.0, [Math]::Min($last + 5.0, [double]$Seconds) - $clock.Elapsed.TotalSeconds)))
        $now = $clock.Elapsed.TotalSeconds
        $dt = $now - $last
        $stamp = [datetime]::UtcNow
        $up = [ChronoSample]::Awake()
        $ac = [ChronoSample]::Power()
        $inputAge = [ChronoSample]::Idle()
        $state = if ($dt -gt 7 -or [Math]::Abs($up-$awake-$dt) -gt 0.25 -or [Math]::Abs(($stamp-$utc).TotalSeconds-$dt) -gt 0.25) {
            'Gap'
        } elseif ($power -ne $ac -or $inputAge -lt 0 -or $idle -lt 0) {
            'Unknown'
        } elseif ($idle -ge 300 -and $inputAge -ge 300) {
            'Idle'
        } elseif ($idle -lt 300 -and $inputAge -lt 300) {
            'Active'
        } else { 'Transition' }
        $rows = foreach ($key in $subjects.Keys) {
            $p = $subjects[$key]
            $p.Refresh()
            if ($p.HasExited) { throw "$key exited early" }
            $cpu = $p.TotalProcessorTime.TotalSeconds
            [pscustomobject]@{
                Utc=$stamp.ToString('o'); Elapsed=$now; Seconds=$dt; State=$state; AC=$ac
                Role=$key; ProcessId=$p.Id; CpuSeconds=($cpu-$previous[$key])
                WorkingMiB=$p.WorkingSet64/1MB; PrivateMiB=$p.PrivateMemorySize64/1MB
                Handles=$p.HandleCount; Threads=$p.Threads.Count
                Db=Get-FileBytes $db; Wal=Get-FileBytes "$db-wal"; Shm=Get-FileBytes "$db-shm"
            }
            $previous[$key] = $cpu
        }
        $rows | Export-Csv "$dir/samples.csv" -Append -Encoding UTF8 @csvOptions
        $last,$idle,$power,$awake,$utc = $now,$inputAge,$ac,$up,$stamp
    } while ($last -lt $Seconds - 0.01)
} finally {
    if ($subjects.Contains('app') -and !$subjects.app.HasExited) {
        $null = $subjects.app.CloseMainWindow()
        if (!$subjects.app.WaitForExit(3000)) { $subjects.app.Kill(); $subjects.app.WaitForExit() }
    }
}
if ($subjects.Contains('daemon')) {
    if (!$subjects.daemon.WaitForExit(45000) -or $subjects.daemon.ExitCode -ne 0) { throw 'Unconfirmed daemon shutdown' }
}
@{ finalBytes=Get-FileBytes $db; elapsed=$last; utc=[datetime]::UtcNow.ToString('o') } |
    ConvertTo-Json | Set-Content "$dir/finished.json"
& "$PSScriptRoot/summarize-r5.ps1" -Directory $dir
