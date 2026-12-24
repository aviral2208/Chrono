#requires -Version 5.1
# Build and verify local Windows x64 preview packages. No install, signing or upload.
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/..").Path
$oldFlags=$env:CARGO_ENCODED_RUSTFLAGS
Push-Location $root
try {
    if(!$env:SystemRoot -or ![Environment]::Is64BitProcess){throw 'Use 64-bit Windows PowerShell.'}
    if($env:RUSTFLAGS -or $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS -or $oldFlags){throw 'Use a clean shell without Rust flag overrides.'}
    $target='x86_64-pc-windows-msvc'
    $meta=cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    if($LASTEXITCODE){throw 'Cannot resolve workspace paths'}
    # Keep build paths out of panic locations, including generated Slint code.
    # Cargo's encoded form preserves spaces in paths. Last matching prefix wins.
    $cargoHome=if($env:CARGO_HOME){(Resolve-Path -LiteralPath $env:CARGO_HOME).Path}else{Join-Path $HOME '.cargo'}
    $paths=[ordered]@{profile=$HOME;cargo=$cargoHome;chrono=$root;build=$meta.target_directory}
    $flags=@('-C','target-feature=+crt-static')
    foreach($entry in $paths.GetEnumerator()){
        $flags+="--remap-path-prefix=$($entry.Value)=/$($entry.Key)"
    }
    $env:CARGO_ENCODED_RUSTFLAGS=$flags -join [char]31
    cargo build --locked --release --target $target -p screentime-app -p screentime-daemon
    if($LASTEXITCODE){throw 'Release build failed'}
    $version=($meta.packages | Where-Object name -eq 'screentime-app').version
    if($version -notmatch '^\d+\.\d+\.\d+$' -or ([version]$version).Major -gt 255 -or
        ([version]$version).Minor -gt 255 -or ([version]$version).Build -gt 65535){throw 'Expected an MSI-compatible numeric version'}
    $tag="Chrono-$version-windows-x64"
    $work=(New-Item -ItemType Directory -Path "$root/target/r7-$([guid]::NewGuid())").FullName
    $stage=(New-Item -ItemType Directory -Path "$work/payload").FullName
    $portable=(New-Item -ItemType Directory -Path "$work/portable").FullName
    $output=(New-Item -ItemType Directory -Path "$work/verified").FullName
    $dump=(Get-Command dumpbin.exe -ErrorAction SilentlyContinue).Source
    if(!$dump){
        $dump=(Get-Item 'C:\Program Files*\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe' | Select-Object -Last 1).FullName
    }
    if(!$dump){throw 'Run from a Visual Studio x64 developer shell with dumpbin.'}
    foreach($name in 'screentime-app.exe','screentime-daemon.exe'){
        $exe=Get-Item "$($meta.target_directory)/$target/release/$name"
        & "$PSScriptRoot/package/check-paths.ps1" -File $exe.FullName -Prefixes $paths.Values
        if($exe.VersionInfo.ProductName -ne 'Chrono' -or $exe.VersionInfo.ProductVersion -ne $version){throw "Version mismatch $name"}
        $imports=& $dump /dependents $exe.FullName
        if($LASTEXITCODE -or ($imports -match '(VCRUNTIME|MSVCP|ucrtbase).*\.dll')){throw "Inspect runtime dependencies for $name"}
        Copy-Item -LiteralPath $exe.FullName -Destination $stage
    }
    Copy-Item LICENSE-MIT "$stage/LICENSE-MIT.txt"
    Copy-Item LICENSE-APACHE "$stage/LICENSE-APACHE.txt"
    Copy-Item crates/app/ui/fonts/OFL.txt "$stage/Inter-OFL.txt"
    Copy-Item "$PSScriptRoot/package/README.txt" $stage
    & "$PSScriptRoot/package/notices.ps1" "$stage/Third-party.txt"
    Copy-Item -LiteralPath $stage -Destination "$portable/bin" -Recurse
    Copy-Item "$PSScriptRoot/package/Chrono.cmd" $portable
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip="$output/$tag-portable.zip"
    $msi="$output/$tag.msi"
    [IO.Compression.ZipFile]::CreateFromDirectory($portable,$zip)
    # Keep Windows Installer COM handles in a short-lived build process.
    $shell = if ($PSVersionTable.PSEdition -eq 'Desktop') { "powershell.exe" } else { "pwsh.exe" }
    & "$PSHOME/$shell" -NoProfile -File "$PSScriptRoot/package/msi.ps1" $stage $msi $version
    if ($LASTEXITCODE) { throw 'MSI generation failed' }
    & "$PSScriptRoot/package/verify.ps1" $msi $zip $stage $version
    foreach($file in $msi,$zip){
        $hash=(Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()
        "$hash  $(Split-Path $file -Leaf)" | Add-Content "$output/SHA256SUMS.txt" -Encoding Ascii
    }
    $dest=Join-Path $root 'dist'
    [void][IO.Directory]::CreateDirectory($dest)
    foreach($file in Get-ChildItem $output -File){
        Copy-Item -LiteralPath $file.FullName -Destination $dest
    }
    foreach($entry in Get-Content "$dest/SHA256SUMS.txt"){
        $expected,$name=$entry -split '  ',2
        if((Get-FileHash -LiteralPath "$dest/$name").Hash -ne $expected){throw "Checksum mismatch for $name"}
    }
    Write-Host "Verified local preview in $dest"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS=$oldFlags
    Pop-Location
}
