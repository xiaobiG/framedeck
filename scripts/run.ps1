param([Parameter(ValueFromRemainingArguments)][string[]]$Files)
$media = foreach ($f in $Files) { (Resolve-Path -LiteralPath $f).Path }
. "$PSScriptRoot/env.ps1"
Get-Item -LiteralPath build/Tools/ffmpeg.exe,build/Tools/ffprobe.exe | Out-Null
& "$PWD\build\FrameDeck.exe" @media
