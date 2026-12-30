# Windows Installer automation. Author a compressed per-user MSI without running it.
param([string]$Stage,[string]$Output,[string]$Version)
$ErrorActionPreference = 'Stop'
$installer = New-Object -ComObject WindowsInstaller.Installer
$db = $installer.OpenDatabase($Output,3)
function Invoke-MsiSql([string]$sql,$record) {
    $view = $db.OpenView($sql)
    try { if ($null -eq $record) { $view.Execute() } else { $view.Execute($record) } }
    catch { throw "$sql - $($_.Exception.Message)" }
    finally { $view.Close() }
}
$columns = @{}
function New-MsiTable($name,$definition,$keys) {
    $parts = $definition.Split(',')
    $fields = foreach ($part in $parts) {
        $field,$type = $part.Split(' ',2)
        "``$field`` $type"
    }
    $columns[$name] = ($parts | ForEach-Object { '`'+$_.Split(' ')[0]+'`' }) -join ','
    $pk = ($keys.Split(',') | ForEach-Object { '`'+$_+'`' }) -join ','
    Invoke-MsiSql "CREATE TABLE ``$name`` ($($fields -join ',') PRIMARY KEY $pk)"
}
function Add-MsiRow($name) {
    $record = $installer.CreateRecord($args.Count)
    for ($i=0;$i -lt $args.Count;$i++) {
        if ($null -eq $args[$i]) { continue }
        if ($args[$i] -is [int]) { $record.IntegerData($i+1) = $args[$i] }
        else { $record.StringData($i+1) = [string]$args[$i] }
    }
    $marks = (@('?') * $args.Count) -join ','
    Invoke-MsiSql "INSERT INTO ``$name`` ($($columns[$name])) VALUES ($marks)" $record
}

$summary = $db.SummaryInformation(12)
$summary.Property(2) = 'Installation Database'
$summary.Property(3) = 'Chrono'
$summary.Property(4) = 'Aviral Varma'
$summary.Property(7) = 'x64;1033'
$summary.Property(9) = [guid]::NewGuid().ToString('B').ToUpperInvariant()
$summary.Property(14) = 500
$summary.Property(15) = 10
$summary.Property(18) = 'Chrono packaging'
$summary.Persist()

# Stable product identity per numeric version. The package code changes on rebuild.
$upgrade = '{829BAAC8-45F2-44E3-B4D0-2608819A2C06}'
$product = '{56E3CDA8-BEF4-4302-B1BB-' + ('{0:X4}{1:X4}{2:X4}' -f ([version]$Version).Major,([version]$Version).Minor,([version]$Version).Build) + '}'
New-MsiTable Property 'Property CHAR(72) NOT NULL,Value CHAR(0) NOT NULL' Property
Add-MsiRow Property ProductCode $product
Add-MsiRow Property ProductLanguage '1033'
Add-MsiRow Property ProductName Chrono
Add-MsiRow Property ProductVersion $Version
Add-MsiRow Property Manufacturer 'Aviral Varma'
Add-MsiRow Property UpgradeCode $upgrade
Add-MsiRow Property SecureCustomProperties 'OLDERCHRONO;NEWERCHRONO'
Add-MsiRow Property ARPNOMODIFY '1'
New-MsiTable Directory 'Directory CHAR(72) NOT NULL,Directory_Parent CHAR(72),DefaultDir CHAR(255) NOT NULL' Directory
Add-MsiRow Directory TARGETDIR $null SourceDir
Add-MsiRow Directory LocalAppDataFolder TARGETDIR '.'
Add-MsiRow Directory Programs LocalAppDataFolder Programs
Add-MsiRow Directory ChronoFolder Programs Chrono
Add-MsiRow Directory ProgramMenuFolder TARGETDIR '.'
New-MsiTable Feature 'Feature CHAR(38) NOT NULL,Feature_Parent CHAR(38),Title CHAR(64),Description CHAR(255),Display SHORT,Level SHORT NOT NULL,Directory_ CHAR(72),Attributes SHORT NOT NULL' Feature
Add-MsiRow Feature Desktop $null Chrono 'Chrono dashboard and background tracker' 1 1 $null 0
New-MsiTable Component 'Component CHAR(72) NOT NULL,ComponentId CHAR(38),Directory_ CHAR(72) NOT NULL,Attributes SHORT NOT NULL,Condition CHAR(255),KeyPath CHAR(72)' Component
New-MsiTable FeatureComponents 'Feature_ CHAR(38) NOT NULL,Component_ CHAR(72) NOT NULL' 'Feature_,Component_'
New-MsiTable Registry 'Registry CHAR(72) NOT NULL,Root SHORT NOT NULL,Key CHAR(255) NOT NULL,Name CHAR(255),Value CHAR(0),Component_ CHAR(72) NOT NULL' Registry
Add-MsiRow Component Application '{7F32AA4D-298A-4DC2-A42E-78A43B8B86DB}' ChronoFolder 260 $null UserMarker
Add-MsiRow Registry UserMarker 1 'Software\Chrono' InstallVersion $Version Application
Add-MsiRow FeatureComponents Desktop Application
# Null filenames remove only empty folders during uninstall.
New-MsiTable RemoveFile 'FileKey CHAR(72) NOT NULL,Component_ CHAR(72) NOT NULL,FileName CHAR(255),DirProperty CHAR(72) NOT NULL,InstallMode SHORT NOT NULL' FileKey
Add-MsiRow RemoveFile EmptyChrono Application $null ChronoFolder 2
Add-MsiRow RemoveFile EmptyPrograms Application $null Programs 2
New-MsiTable Shortcut 'Shortcut CHAR(72) NOT NULL,Directory_ CHAR(72) NOT NULL,Name CHAR(128) NOT NULL,Component_ CHAR(72) NOT NULL,Target CHAR(255) NOT NULL,Arguments CHAR(255),Description CHAR(255),Hotkey SHORT,Icon_ CHAR(72),IconIndex SHORT,ShowCmd SHORT,WkDir CHAR(72)' Shortcut
Add-MsiRow Shortcut Launch ProgramMenuFolder Chrono Application '[#F1]' $null 'Chrono dashboard' $null $null $null 1 ChronoFolder
New-MsiTable File 'File CHAR(72) NOT NULL,Component_ CHAR(72) NOT NULL,FileName CHAR(255) NOT NULL,FileSize LONG NOT NULL,Version CHAR(72),Language CHAR(20),Attributes SHORT,Sequence SHORT NOT NULL' File
New-MsiTable Media 'DiskId SHORT NOT NULL,LastSequence SHORT NOT NULL,DiskPrompt CHAR(64),Cabinet CHAR(255),VolumeLabel CHAR(32),Source CHAR(72)' DiskId
$files = @(Get-Item "$Stage/screentime-app.exe") + @(Get-ChildItem $Stage -File | Where-Object Name -ne 'screentime-app.exe' | Sort-Object Name)
$ddf = @('.OPTION EXPLICIT','.Set Cabinet=on','.Set Compress=on','.Set CompressionType=MSZIP','.Set CabinetNameTemplate=payload.cab','.Set DiskDirectoryTemplate=.','.Set MaxDiskSize=0','.Set MaxCabinetSize=0')
$n=0
foreach ($file in $files) {
    $n++
    $ver=$null
    $language=$null
    if ($file.Extension -eq '.exe') {
        $ver="$Version.0"
        $language='1033' # Translation 0x409 in windows_resources.rs
    }
    Add-MsiRow File "F$n" Application "CHRONO$n$($file.Extension)|$($file.Name)" ([int]$file.Length) $ver $language 512 $n
    $ddf += '"'+$file.Name+'" F'+$n
}
Add-MsiRow Media 1 $n $null '#payload.cab' $null $null
$work=Split-Path $Stage
Push-Location $work
try {
    # All inputs are allowlisted and have ASCII names.
    $ddf = $ddf -replace '^"','"payload\'
    $ddf | Set-Content files.ddf -Encoding Ascii
    & makecab.exe /F files.ddf | Out-Null
    if ($LASTEXITCODE) { throw 'Cabinet compression failed' }
} finally { Pop-Location }
$stream=$installer.CreateRecord(2)
$stream.StringData(1)='payload.cab'
$stream.SetStream(2,"$work\payload.cab")
Invoke-MsiSql 'INSERT INTO `_Streams` (`Name`,`Data`) VALUES (?,?)' $stream

New-MsiTable Upgrade 'UpgradeCode CHAR(38) NOT NULL,VersionMin CHAR(20),VersionMax CHAR(20),Language CHAR(255),Attributes LONG NOT NULL,Remove CHAR(255),ActionProperty CHAR(72) NOT NULL' 'UpgradeCode,VersionMin,VersionMax,Language,Attributes'
Add-MsiRow Upgrade $upgrade '0.0.0' $Version $null 256 $null OLDERCHRONO
Add-MsiRow Upgrade $upgrade $Version $null $null 2 $null NEWERCHRONO
New-MsiTable LaunchCondition 'Condition CHAR(255) NOT NULL,Description CHAR(255) NOT NULL' Condition
Add-MsiRow LaunchCondition 'NOT ALLUSERS AND VersionNT64' 'Install Chrono for the current user on 64-bit Windows.'
Add-MsiRow LaunchCondition 'NOT NEWERCHRONO OR Installed' 'A newer version of Chrono is installed.'
# Never remove another copy's opt-in Run entry. Require the owner to turn
# off sign-in before ordinary removal. Keep it during an in-place upgrade.
New-MsiTable RegLocator 'Signature_ CHAR(72) NOT NULL,Root SHORT NOT NULL,Key CHAR(255) NOT NULL,Name CHAR(255),Type SHORT' Signature_
Add-MsiRow RegLocator RunEntry 1 'Software\Microsoft\Windows\CurrentVersion\Run' Screentime 18
# AppSearch queries Signature even for a raw registry value. Keep the table
# present but empty so RunEntry is not treated as a file search.
New-MsiTable Signature 'Signature CHAR(72) NOT NULL,FileName CHAR(255) NOT NULL,MinVersion CHAR(20),MaxVersion CHAR(20),MinSize LONG,MaxSize LONG,MinDate LONG,MaxDate LONG,Languages CHAR(255)' Signature
New-MsiTable AppSearch 'Property CHAR(72) NOT NULL,Signature_ CHAR(72) NOT NULL' 'Property,Signature_'
Add-MsiRow AppSearch CHRONORUN RunEntry
New-MsiTable CustomAction 'Action CHAR(72) NOT NULL,Type SHORT NOT NULL,Source CHAR(72),Target CHAR(0)' Action
Add-MsiRow CustomAction SetRunPrefix 51 RunPrefix '"[ChronoFolder]screentime-daemon.exe" '
Add-MsiRow CustomAction CheckRunEntry 19 $null 'Turn off Start with Windows in Chrono Tracker settings before uninstalling.'
New-MsiTable InstallExecuteSequence 'Action CHAR(72) NOT NULL,Condition CHAR(255),Sequence SHORT' Action
$steps=[ordered]@{
    FindRelatedProducts=25; AppSearch=50; LaunchConditions=100; ValidateProductID=700
    CostInitialize=800; FileCost=900; CostFinalize=1000; InstallValidate=1400
    SetRunPrefix=1410; CheckRunEntry=1420
    InstallInitialize=1500; RemoveExistingProducts=1510; ProcessComponents=1600
    UnpublishFeatures=1800; RemoveRegistryValues=2600; RemoveShortcuts=3200
    RemoveFiles=3500; RemoveFolders=3600; InstallFiles=4000; CreateShortcuts=4500
    WriteRegistryValues=5000; RegisterUser=6000; RegisterProduct=6100
    PublishFeatures=6300; PublishProduct=6400; InstallFinalize=6600
}
foreach ($action in $steps.Keys) {
    $condition = switch ($action) {
        RemoveExistingProducts { 'OLDERCHRONO' }
        CheckRunEntry { 'REMOVE~="ALL" AND NOT UPGRADINGPRODUCTCODE AND CHRONORUN AND CHRONORUN ~<< RunPrefix' }
        default { $null }
    }
    Add-MsiRow InstallExecuteSequence $action $condition $steps[$action]
}
New-MsiTable _Validation 'Table CHAR(32) NOT NULL,Column CHAR(32) NOT NULL,Nullable CHAR(4) NOT NULL,MinValue LONG,MaxValue LONG,KeyTable CHAR(255),KeyColumn SHORT,Category CHAR(32),Set CHAR(255),Description CHAR(255)' 'Table,Column'
# Standard MSI constraints for the columns authored above, in table order
# within each row. Omitted trailing fields and empty fields are SQL NULL.
foreach ($line in Get-Content -LiteralPath "$PSScriptRoot/validation.psv") {
    $fields = $line.Split('|')
    $values = [object[]]::new(10)
    for ($j=0; $j -lt $fields.Count; $j++) {
        if (!$fields[$j]) { continue }
        if ($j -in 3,4,6) { $values[$j] = [int]$fields[$j] }
        else { $values[$j] = $fields[$j] }
    }
    Add-MsiRow _Validation @values
}
$db.Commit()
# Close the COM database before the independent read-only verification.
[void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($summary)
[void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($db)
