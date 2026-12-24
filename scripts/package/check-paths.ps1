# Search embedded path bytes without printing private paths into CI logs.
param(
    [Parameter(Mandatory)][string]$File,
    [Parameter(Mandatory)][string[]]$Prefixes
)
$ErrorActionPreference='Stop'
$bytes=[IO.File]::ReadAllBytes($File)
# A one-byte mapping also catches UTF-16 strings at odd byte offsets.
$raw=[Text.Encoding]::GetEncoding(28591)
$image=$raw.GetString($bytes)
foreach($prefix in $Prefixes){
    foreach($path in $prefix.Replace('/','\'),$prefix.Replace('\','/')){
        foreach($encoding in [Text.Encoding]::UTF8,[Text.Encoding]::Unicode){
            $pattern=$raw.GetString($encoding.GetBytes($path))
            if($image.IndexOf($pattern,[StringComparison]::OrdinalIgnoreCase) -ge 0){
                throw "Local build path embedded in $([IO.Path]::GetFileName($File))"
            }
        }
    }
}
