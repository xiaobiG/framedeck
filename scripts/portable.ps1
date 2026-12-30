# PowerShell 7, x64 VS 2022. Produce a fresh ZIP without reading any user Data.
param([string]$MediaBin, [switch]$Sandbox)
. "$PSScriptRoot/env.ps1"
if (!$MediaBin) { $MediaBin = $env:FRAMEDECK_MEDIA_BIN }
$MediaBin = (Resolve-Path -LiteralPath $MediaBin).Path
if (!(Test-Path .deps/mpv-Copyright.txt)) { throw 'Run scripts/setup.ps1 first.' }
if ((Get-FileHash -LiteralPath .deps/mpv/libmpv-2.dll).Hash -ne '0CDEA144D82472C0FA7B74E6184D30CBEA123D2BCAD9F4F8DEC9BDED4FCCB62A') {
    throw 'Unexpected libmpv binary'
}
& "$PSScriptRoot/mpvqt.ps1"
& "$PSScriptRoot/build.ps1" -MediaBin $MediaBin
$info = (Get-Item -LiteralPath 'build/FrameDeck.exe').VersionInfo
$version = $info.ProductVersion
$deps = dumpbin.exe /nologo /dependents build/FrameDeck.exe
Assert-FrameDeckCommand 'Verify non-test executable'
if (!$version -or ($deps -match 'Qt6Test') -or !(Select-String -Path build/CMakeCache.txt -Pattern '^FRAMEDECK_SMOKE:BOOL=(OFF|FALSE|0)$' -Quiet)) {
    throw 'Expected a versioned application without the smoke driver'
}
$crt = Join-Path $env:VCToolsRedistDir 'x64/Microsoft.VC143.CRT'
$crtVersion = (Get-Item -LiteralPath "$crt/vcruntime140.dll").VersionInfo.FileVersion
$work = Join-Path $PWD ("build/portable-" + [guid]::NewGuid().ToString('N'))
$dest = "$work/FrameDeck"
$runtime = "$work/qt"
New-Item -ItemType Directory -Path $dest,$runtime | Out-Null
Copy-Item -LiteralPath 'build/FrameDeck.exe','.deps/mpv/libmpv-2.dll','.deps/prefix/bin/MpvQt.dll','packaging/README.txt','LICENSE' -Destination $dest
# Use app-local CRT DLLs from the VS redist, never ship an installer or copy System32.
Copy-Item -Path "$crt/*.dll" -Destination $dest
& "$PSScriptRoot/media-tools.ps1" -Destination "$dest/Tools" -Source $MediaBin -Pinned
Copy-Item -LiteralPath 'build/Tools/FrameDeck-demo.mp4' -Destination "$dest/Tools"
windeployqt --release --dir "$runtime" --qmldir "$PWD/app" --no-translations --no-compiler-runtime --no-system-d3d-compiler --no-system-dxc-compiler --skip-plugin-types qmltooling,generic --verbose 0 "$dest/FrameDeck.exe"
Assert-FrameDeckCommand 'Qt deployment'
# Basic is fixed in main.cpp. Omit optional control styles, their assets and developer metadata.
foreach ($file in Get-ChildItem -LiteralPath $runtime -Recurse -File) {
    $relative = [IO.Path]::GetRelativePath($runtime, $file.FullName).Replace('\','/')
    if ($relative -match '^(generic|qmltooling)/' -or
        $relative -match '^qml/QtQuick/Controls/(FluentWinUI3|Fusion|Imagine|Material|Universal|Windows)/' -or
        $relative -match '^Qt6QuickControls2(FluentWinUI3|Fusion|Imagine|Material|Universal|Windows)' -or
        $relative -match '\.qmltypes$') { continue }
    $target = Join-Path $dest $relative
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target)) | Out-Null
    Copy-Item -LiteralPath $file.FullName -Destination $target
}
@('[Paths]','Prefix=.','Plugins=.','QmlImports=qml') | Set-Content -Encoding ascii -LiteralPath "$dest/qt.conf"
& "$PSScriptRoot/notices.ps1" -Dest "$dest/Licenses" -MediaBin $MediaBin
[ordered]@{
    product='FrameDeck'; version=$version; platform='windows-x64'
    qt='6.8.3'; mpvqt='1.2.1 (host config disabled)'; libmpv='afd386480c (gpl)'
    ffmpeg='2024-01-17-git-8e23ebe6f9-full_build-www.gyan.dev'
    rust=(rustc --version); vcRuntime=$crtVersion
} | ConvertTo-Json | Set-Content -LiteralPath "$dest/build.json"
foreach ($file in 'FrameDeck.exe','MpvQt.dll','libmpv-2.dll','msvcp140.dll','vcruntime140_1.dll','Qt6Core.dll','platforms/qwindows.dll','qml/QtQuick/Controls/Basic/qmldir','Tools/ffmpeg.exe','Tools/ffprobe.exe') {
    if (!(Test-Path -LiteralPath "$dest/$file" -PathType Leaf)) { throw "Missing $file" }
}
$manifest = foreach ($file in Get-ChildItem -LiteralPath $dest -Recurse -File | Sort-Object FullName) {
    $name = [IO.Path]::GetRelativePath($dest, $file.FullName).Replace('\','/')
    if ($name -cne 'Tools/FrameDeck-demo.mp4' -and $name -match '(^Data/|^Clips/|Qt6Test|qmldbg_|\.pdb$|\.sqlite3|\.ini$|\.log$|\.mp4$|\.part$)') { throw "Unexpected $name" }
    "$((Get-FileHash -LiteralPath $file.FullName).Hash)  $name"
}
$manifest | Set-Content -Encoding ascii -LiteralPath "$dest/files.sha256"
$zipName = "FrameDeck-$version-win64-portable.zip"
# Write and test the complete new archive before replacing a previous ZIP. Never touch an extracted tree.
$zip = "$work/$zipName"
[IO.Compression.ZipFile]::CreateFromDirectory($dest, $zip, [IO.Compression.CompressionLevel]::Optimal, $true)
& "$env:ProgramFiles/7-Zip/7z.exe" t $zip -bso0 -bsp0
Assert-FrameDeckCommand 'ZIP integrity'
$output = Join-Path $PWD 'out'
[IO.Directory]::CreateDirectory($output) | Out-Null
$hash = (Get-FileHash -LiteralPath $zip).Hash
[IO.File]::Move($zip, "$output/$zipName", $true)
"$hash  $zipName" | Set-Content -Encoding ascii -LiteralPath "$output/$zipName.sha256"
if ($Sandbox) { & "$PSScriptRoot/sandbox.ps1" -Archive "$output/$zipName" }
Write-Output "$output/$zipName"
Write-Output "SHA256 $hash"
