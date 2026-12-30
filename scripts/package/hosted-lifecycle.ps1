# Only run in the disposable hosted job. Never use a developer's profile.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:HOST_KIND -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:GITHUB_REPOSITORY -ne 'aviral2208/Chrono') {
    throw 'Requires the disposable GitHub-hosted Chrono Windows runner'
}
$manifest = 'dist/SHA256SUMS.txt'
if ((Get-FileHash $manifest).Hash -ne $env:EXPECTED_HASH) { throw 'Wrong manifest' }
$msi = (Get-Item dist/Chrono-0.1.0-windows-x64.msi).FullName
$zip = (Get-Item dist/Chrono-0.1.0-windows-x64-portable.zip).FullName
foreach ($file in $msi,$zip) {
    $line = "$( (Get-FileHash $file).Hash )  $(Split-Path $file -Leaf)"
    if ((Get-Content $manifest) -notcontains $line) { throw 'Asset mismatch' }
}
$dir = "$env:LOCALAPPDATA\Programs\Chrono"
$link = "$([Environment]::GetFolderPath('Programs'))\Chrono.lnk"
$key = 'HKCU:\Software\Chrono'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if ((Test-Path $dir) -or (Test-Path $link) -or (Test-Path $key) -or
    (Get-ItemProperty $run -Name Screentime -ErrorAction SilentlyContinue)) { throw 'Profile not empty' }
$work = Join-Path $env:RUNNER_TEMP 'Chrono check'
Expand-Archive -LiteralPath $zip -DestinationPath $work
# Exercise major upgrade with an older MSI identity and the same test payload.
$older = "$work\older.msi"
Copy-Item -LiteralPath "$work\bin" -Destination "$work\payload" -Recurse
pwsh -NoProfile -File "$PSScriptRoot/msi.ps1" "$work\payload" $older 0.0.9
if ($LASTEXITCODE) { throw 'Fixture creation failed' }
& "$PSScriptRoot/check-upgrade.ps1" -Older $older -Newer $msi
function Invoke-ChronoInstaller($operation,$path,$expected=0) {
    $log = Join-Path $work "$([guid]::NewGuid()).log"
    $p = Start-Process msiexec.exe -ArgumentList "$operation ""$path"" /qn /norestart /L*v ""$log""" -Wait -PassThru -WindowStyle Hidden
    if ($p.ExitCode -ne $expected -and (Test-Path $log)) {
        Get-Content $log | Where-Object { $_ -match 'Return value 3|Error [0-9]{4}|Action start|Product: Chrono --|Note: 1:' } |
            Select-Object -Last 14 | ForEach-Object { Write-Host ($_ -replace [regex]::Escape($HOME),'<profile>') }
    }
    if ($p.ExitCode -ne $expected) { throw "$operation expected $expected, got $($p.ExitCode)" }
    Write-Host "$operation $(Split-Path $path -Leaf) returned $expected"
}
function Assert-ChronoInstalled($version) {
    if ((Get-ItemPropertyValue $key InstallVersion) -ne $version -or !(Test-Path $link)) { throw 'Marker or shortcut missing' }
    foreach ($file in Get-ChildItem "$work\bin" -File) {
        if ((Get-FileHash "$dir\$($file.Name)").Hash -ne (Get-FileHash $file.FullName).Hash) { throw "Mismatch $($file.Name)" }
    }
}
function Assert-ChronoRemoved {
    if ((Test-Path $dir) -or (Test-Path $link) -or (Get-ItemProperty $key -Name InstallVersion -ErrorAction SilentlyContinue)) { throw 'Removal incomplete' }
}
Invoke-ChronoInstaller /i $older
Assert-ChronoInstalled '0.0.9'
$db = "$work\history.db"
$daemon = Start-Process "$dir\screentime-daemon.exe" -ArgumentList "--db ""$db"" --no-tray --run-for 3" -Wait -PassThru -WindowStyle Hidden
if ($daemon.ExitCode -or !(Test-Path $db)) { throw 'Isolated daemon failed' }
$history = (Get-FileHash $db).Hash
Invoke-ChronoInstaller /i $msi
Assert-ChronoInstalled '0.1.0'
Invoke-ChronoInstaller /i $older 1603
Assert-ChronoInstalled '0.1.0'
Remove-Item -LiteralPath "$dir\screentime-app.exe",$link
Invoke-ChronoInstaller /faums $msi
Assert-ChronoInstalled '0.1.0'
if (Get-ItemProperty $run -Name Screentime -ErrorAction SilentlyContinue) { throw 'Unexpected startup entry' }
New-Item -Path $run -Force | Out-Null
Set-ItemProperty $run Screentime """$dir\screentime-daemon.exe"" --help"
Invoke-ChronoInstaller /x $msi 1603
Assert-ChronoInstalled '0.1.0'
Set-ItemProperty $run Screentime 'unrelated-test-marker'
Invoke-ChronoInstaller /x $msi
Assert-ChronoRemoved
if ((Get-FileHash $db).Hash -ne $history) { throw 'Isolated history changed' }
if ((Get-ItemPropertyValue $run Screentime) -ne 'unrelated-test-marker') { throw 'Unrelated value removed' }
Remove-ItemProperty $run Screentime
Invoke-ChronoInstaller /i $msi
Assert-ChronoInstalled '0.1.0'
Invoke-ChronoInstaller /x $msi
Assert-ChronoRemoved
