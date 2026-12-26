$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -version '[17.0,18.0)' -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install Visual Studio 2022 C++ x64 build tools including CMake and Ninja.' }
Import-Module "$vs\Common7\Tools\Microsoft.VisualStudio.DevShell.dll"
Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
$env:CARGO_HOME = "$PWD\.deps\cargo"
$env:RUSTUP_HOME = "$PWD\.deps\rustup"
# Keep the checkout and user profile out of Rust panic locations in release binaries.
$env:CARGO_PROFILE_RELEASE_DEBUG = '0'
$env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$PWD=/src", "--remap-path-prefix=$($PWD.Path.Replace('\','/'))=/src") -join [char]31
$env:QT_ROOT = "$PWD\.deps\qt\6.8.3\msvc2022_64"
$env:QMAKE = "$env:QT_ROOT\bin\qmake.exe"
$env:CMAKE_PREFIX_PATH = "$env:QT_ROOT;$PWD\.deps\prefix"
$env:FRAMEDECK_MEDIA_BIN = "$PWD\.deps\media\ffmpeg-2024-01-17-git-8e23ebe6f9-full_build\bin"
$env:PATH = "$env:CARGO_HOME\bin;$env:QT_ROOT\bin;$PWD\.deps\prefix\bin;$PWD\.deps\mpv;$env:FRAMEDECK_MEDIA_BIN;$env:PATH"

function Assert-FrameDeckCommand([string] $label) {
    if ($LASTEXITCODE -ne 0) { throw "$label failed ($LASTEXITCODE)" }
}
