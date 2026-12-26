# Desktop tools are always local. Only the packaging step requires a pinned build.
param([Parameter(Mandatory)][string]$Destination, [string]$Source, [switch]$Pinned)
$ErrorActionPreference = 'Stop'
$hashes = @{
    'ffmpeg.exe'  = 'ACE905209CE89707BAEFE51BB2BA64A1B2651A347F6C4A2ACD25853CC4277C1E'
    'ffprobe.exe' = '98A589AFA806BEFCE420C0D76D6EE2BF72DF2DF57BA781FA99CF3B347972734C'
}
if (!$Source) { $Source = $env:FRAMEDECK_MEDIA_BIN }
if (!$Source -or !(Test-Path -LiteralPath $Source -PathType Container)) {
    throw 'Media tools unavailable. Run scripts/setup.ps1 first.'
}
New-Item -ItemType Directory -Force -Path $Destination | Out-Null
foreach ($name in $hashes.Keys) {
    $file = Join-Path $Source $name
    if ($Pinned -and (Get-FileHash -LiteralPath $file).Hash -ne $hashes[$name]) {
        throw "Unexpected $name. Supply the pinned Gyan 2024-01-17-git-8e23ebe6f9 full build or review hashes and notices before upgrading."
    }
    $target = Join-Path $Destination $name
    if ([IO.Path]::GetFullPath($file) -eq [IO.Path]::GetFullPath($target)) { continue }
    if (!(Test-Path -LiteralPath $target) -or (Get-FileHash -LiteralPath $target).Hash -ne (Get-FileHash -LiteralPath $file).Hash) {
        Copy-Item -LiteralPath $file -Destination $Destination
    }
}
