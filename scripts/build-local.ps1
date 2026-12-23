#requires -Version 5.1
# Local Windows preview. Keep the generated shortcuts and demo data off Git.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/..").Path
$folder = Join-Path $root 'Chrono-local'
$bin = Join-Path $folder 'bin'
$demo = Join-Path $folder 'demo.db'
Push-Location $root
try {
    cargo build --locked --release -p screentime-app -p screentime-daemon -p screentime-cli
    if ($LASTEXITCODE) { throw 'Release build failed.' }
    [void][IO.Directory]::CreateDirectory($bin)
    foreach ($name in 'screentime-app.exe','screentime-daemon.exe') {
        $source = Join-Path "$root\target\release" $name
        $dest = Join-Path $bin $name
        if (!(Test-Path -LiteralPath $dest) -or
            (Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $dest).Hash) {
            Copy-Item -LiteralPath $source -Destination $dest
        }
    }
    if (!(Test-Path -LiteralPath $demo)) {
        & "$root\target\release\screentime-cli.exe" seed-demo --db $demo --days 400 --seed 42 --at 2026-12-19T17:35:00+05:30
        if ($LASTEXITCODE) { throw 'Demo generation failed.' }
    }
    $shell = New-Object -ComObject WScript.Shell
    foreach ($name in 'Chrono','Chrono Demo') {
        $link = $shell.CreateShortcut("$folder\$name.lnk")
        $link.TargetPath = "$bin\screentime-app.exe"
        $link.WorkingDirectory = $bin
        if ($name -eq 'Chrono Demo') {
            $link.Arguments = '--demo --db "' + $demo + '"'
            $link.Description = 'Show synthetic history with a fixed review date'
        } else {
            $link.Arguments = ''
            $link.Description = 'Open Chrono with your local history'
        }
        $link.Save()
    }
    Write-Output $folder
} finally {
    Pop-Location
}
