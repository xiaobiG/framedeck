# Create a local runnable development folder. Not a redistributable release.
param([ValidateSet('FrameDeck','FrameDeck-S2','FrameDeck-S3','FrameDeck-S3.1','FrameDeck-Test')][string]$Name='FrameDeck')
. "$PSScriptRoot/env.ps1"
$dest = "$PWD/out/$Name"
New-Item -Path $dest -ItemType Directory -Force | Out-Null
Copy-Item -LiteralPath "$PWD/build/FrameDeck.exe","$PWD/.deps/mpv/libmpv-2.dll" -Destination $dest
Get-ChildItem .deps/prefix/bin -Filter '*MpvQt*.dll' | Copy-Item -Destination $dest
& "$PSScriptRoot/media-tools.ps1" -Destination "$dest/Tools"
Copy-Item -LiteralPath 'build/Tools/FrameDeck-demo.mp4' -Destination "$dest/Tools"
windeployqt --release --qmldir "$PWD/app" --no-translations --no-compiler-runtime "$dest/FrameDeck.exe"
Assert-FrameDeckCommand 'windeployqt'
Write-Output "$dest/FrameDeck.exe"
