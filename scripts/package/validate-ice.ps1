#requires -Version 5.1
# Validate a trusted local build on a disposable copy. Never install the MSI.
param(
    [Parameter(Mandatory)][string]$Msi,
    [Parameter(Mandatory)][string]$Validator,
    [Parameter(Mandatory)][string]$Cube
)
$ErrorActionPreference = 'Stop'
$tool = (Get-Item -LiteralPath $Validator).FullName
$rules = (Get-Item -LiteralPath $Cube).FullName
$source = Get-Item -LiteralPath $Msi
$hash = (Get-FileHash -LiteralPath $source.FullName -Algorithm SHA256).Hash
$work = New-Item -ItemType Directory -Path "$PSScriptRoot/../../target/ice-$([guid]::NewGuid())"
$copy = Join-Path $work.FullName 'package.msi'
$report = Join-Path $work.FullName 'validation.txt'
Copy-Item -LiteralPath $source.FullName -Destination $copy
if ((Get-FileHash -LiteralPath $copy).Hash -ne $hash) { throw 'MSI copy mismatch' }
Write-Host "$($source.Name) SHA256 $hash"
Write-Host "ICE report: $report"
& $tool $copy $rules > $report
$result = $LASTEXITCODE
$lines = Get-Content -LiteralPath $report
$lines | Where-Object { $_ -match '^\S+\s+(ERROR|WARNING)\s' }
if ($result -ne 0 -or !($lines -match '^ICE03\s+INFO\s') -or
    !($lines -match '^ICE105\s+INFO\s') -or ($lines -match '^\S+\s+ERROR\s')) {
    throw "ICE validation incomplete or failed (exit $result)"
}
if ((Get-FileHash -LiteralPath $source.FullName).Hash -ne $hash) { throw 'Source MSI changed' }
