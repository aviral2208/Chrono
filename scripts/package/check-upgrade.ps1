#requires -Version 5.1
# Read only. Pass two independently verified builds before VM testing.
param(
    [Parameter(Mandatory)][string]$Older,
    [Parameter(Mandatory)][string]$Newer
)
$ErrorActionPreference = 'Stop'
$installer = New-Object -ComObject WindowsInstaller.Installer
function Read-ChronoPackage([string]$Path) {
    $file = Get-Item -LiteralPath $Path
    $db = $installer.OpenDatabase($file.FullName, 0)
    $view = $db.OpenView('SELECT `Property`, `Value` FROM `Property`')
    $properties = @{}
    try {
        $null = $view.Execute()
        while ($row = $view.Fetch()) {
            $properties[$row.StringData(1)] = $row.StringData(2)
        }
    } finally { $view.Close() }
    $summary = $db.SummaryInformation(0)
    if ($properties.ProductName -ne 'Chrono' -or $properties.ALLUSERS -or
        $summary.Property(7) -ne 'x64;1033' -or $summary.Property(15) -ne 10 -or
        $properties.ProductVersion -notmatch '^\d+\.\d+\.\d+$') {
        throw "Unexpected Chrono package: $Path"
    }
    [pscustomobject]@{
        Version = [version]$properties.ProductVersion
        Product = [guid]$properties.ProductCode
        Package = [guid]$summary.Property(9)
        Upgrade = [guid]$properties.UpgradeCode
        SHA256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
    }
}
$before = Read-ChronoPackage $Older
$after = Read-ChronoPackage $Newer
if ($before.Version -ge $after.Version) { throw 'Expected an increasing product version' }
if ($before.Upgrade -ne $after.Upgrade -or $before.Upgrade -eq [guid]::Empty) {
    throw 'Expected a shared upgrade code'
}
if ($before.Product -eq $after.Product -or $before.Package -eq $after.Package) {
    throw 'Expected distinct product and package codes'
}
$before
$after
