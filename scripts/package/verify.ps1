# Verify only freshly generated packages. This script never invokes msiexec.
param($Msi,$Zip,$Stage,$Version)
$ErrorActionPreference='Stop'
$work=Split-Path $Stage
$installer=New-Object -ComObject WindowsInstaller.Installer
$db=$installer.OpenDatabase($Msi,0)
function Read-MsiValue($sql) {
    $view=$db.OpenView($sql)
    try {
        $null=$view.Execute()
        $row=$view.Fetch()
        if ($null -ne $row) { return $row.StringData(1) }
    } finally {$null=$view.Close()}
}
$props=@{ProductName='Chrono';ProductVersion=$Version;ALLUSERS=$null}
foreach($name in $props.Keys) {
    $actual=Read-MsiValue "SELECT ``Value`` FROM ``Property`` WHERE ``Property``='$name'"
    if($actual -ne $props[$name]) {throw "Unexpected MSI property $name ($actual vs $($props[$name]))"}
}
$summary=$db.SummaryInformation(0)
if($summary.Property(7) -ne 'x64;1033' -or $summary.Property(15) -ne 10){throw 'Unexpected platform or installation context'}
$checks = @(
    @('SELECT `Directory_Parent` FROM `Directory` WHERE `Directory`=''ChronoFolder''','Programs'),
    @('SELECT `Directory_Parent` FROM `Directory` WHERE `Directory`=''Programs''','LocalAppDataFolder'),
    @('SELECT `Target` FROM `Shortcut` WHERE `Shortcut`=''Launch''','[#F1]'),
    @('SELECT `VersionMax` FROM `Upgrade` WHERE `ActionProperty`=''OLDERCHRONO''',$Version),
    @('SELECT `VersionMin` FROM `Upgrade` WHERE `ActionProperty`=''NEWERCHRONO''',$Version),
    @('SELECT `Condition` FROM `InstallExecuteSequence` WHERE `Action`=''RemoveExistingProducts''','OLDERCHRONO'),
    @('SELECT `Name` FROM `RegLocator` WHERE `Signature_`=''RunEntry''','Screentime'),
    @('SELECT `Cabinet` FROM `Media` WHERE `DiskId`=1','#payload.cab')
)
foreach ($check in $checks) {
    if ((Read-MsiValue $check[0]) -ne $check[1]) { throw "Invalid MSI mapping: $($check[0])" }
}
$view=$db.OpenView('SELECT `Data` FROM `_Streams` WHERE `Name` = ''payload.cab''')
$null=$view.Execute()
$stream=$view.Fetch()
# Format 1 returns one character for every original byte.
$cab="$work/checked.cab"
[IO.File]::WriteAllBytes($cab,[Text.Encoding]::GetEncoding(28591).GetBytes($stream.ReadStream(1,$stream.DataSize(1),1)))
$null=$view.Close()
if((Get-FileHash $cab).Hash -ne (Get-FileHash "$work/payload.cab").Hash){throw 'Embedded cabinet differs'}
$extract=(New-Item -ItemType Directory "$work/checked-msi").FullName
& "$env:SystemRoot/System32/expand.exe" $cab '-F:*' $extract | Out-Null
if($LASTEXITCODE){throw 'Cabinet extraction failed'}
$unzip="$work/checked-zip"
[IO.Compression.ZipFile]::ExtractToDirectory($Zip,$unzip)
$view=$db.OpenView('SELECT `File`,`FileName`,`FileSize` FROM `File`')
$null=$view.Execute()
$files=@(Get-ChildItem $Stage -File)
$seen=@{}
while($row=$view.Fetch()){
    $id=$row.StringData(1)
    $name=$row.StringData(2).Split('|')[-1]
    if ($id -eq 'F1' -and $name -ne 'screentime-app.exe') { throw 'Incorrect shortcut target' }
    if($name -notin $files.Name -or $seen.ContainsKey($name)){throw "Unexpected MSI file $name"}
    $seen[$name]=$true
    $original=Get-Item -LiteralPath "$Stage/$name"
    if($row.IntegerData(3) -ne $original.Length){throw "Unexpected MSI size $name"}
    $hash=(Get-FileHash $original.FullName).Hash
    foreach($copy in "$extract/$id","$unzip/bin/$name"){
        if((Get-FileHash -LiteralPath $copy).Hash -ne $hash){throw "Mismatch $copy"}
    }
}
$null=$view.Close()
if($seen.Count -ne $files.Count -or @(Get-ChildItem $extract -File -Recurse).Count -ne $files.Count -or
   @(Get-ChildItem $unzip -File -Recurse).Count -ne ($files.Count+1)){throw 'Unexpected package contents'}
if((Get-FileHash "$unzip/Chrono.cmd").Hash -ne (Get-FileHash "$PSScriptRoot/Chrono.cmd").Hash){throw 'Launcher mismatch'}
Write-Host "Verified MSI and portable ZIP against $($seen.Count) staged files and portable launcher."
