# Run in PowerShell 7. All fetched tools and libraries stay under .deps.
. "$PSScriptRoot/env.ps1"
New-Item -ItemType Directory -Path .deps -Force | Out-Null

function Get-FrameDeckDependency([string] $url, [string] $dest, [string] $hash) {
    if (!(Test-Path -LiteralPath $dest)) {
        curl.exe -fLsS --retry 3 --remove-on-error $url -o $dest
        Assert-FrameDeckCommand $dest
    }
    if ((Get-FileHash -LiteralPath $dest).Hash -ne $hash) {
        throw "Unexpected checksum for $dest. Check the download before retrying."
    }
}

function Get-FrameDeckSource([string] $project, [string] $tag, [string] $rev, [string] $dest) {
    if (!(Test-Path -LiteralPath $dest)) {
        git clone --depth 1 --branch $tag "https://github.com/$project.git" $dest
        Assert-FrameDeckCommand $project
    }
    if ((git -C $dest rev-parse HEAD) -ne $rev) { throw "Unexpected revision for $project" }
}

if (!(Test-Path "$env:CARGO_HOME/bin/rustup.exe")) {
    $url = 'https://static.rust-lang.org/rustup/archive/1.29.4/x86_64-pc-windows-msvc/rustup-init.exe'
    $hash = '0DC87B5146CAE6CC2F7DD73BA0C44D5937CDBB50B3937D6A5BB3B9A8F303876B'
    Get-FrameDeckDependency $url .deps/rustup-init.exe $hash
    & .deps/rustup-init.exe -y --no-modify-path --profile minimal --default-toolchain 1.101.0
    Assert-FrameDeckCommand 'rustup'
}
rustup default 1.101.0
Assert-FrameDeckCommand 'Pinned Rust toolchain'
rustup component add rustfmt clippy
Assert-FrameDeckCommand 'Rust components'
Get-FrameDeckDependency 'https://github.com/GyanD/codexffmpeg/releases/download/2024-01-17-git-8e23ebe6f9/ffmpeg-2024-01-17-git-8e23ebe6f9-full_build.7z' .deps/ffmpeg.7z 3AE40561C760D0C48A5E1F19A0050666BE4B4D753EB8E44412E05949A590D4C5
& "$env:ProgramFiles\7-Zip\7z.exe" x .deps/ffmpeg.7z '-o.deps/media' -y -bso0
Assert-FrameDeckCommand 'FFmpeg extraction'
& "$PSScriptRoot/media-tools.ps1" -Source $env:FRAMEDECK_MEDIA_BIN -Destination $env:FRAMEDECK_MEDIA_BIN -Pinned
if (!(Test-Path "$env:QT_ROOT/bin/Qt6Quick.dll")) {
    python -m pip install --disable-pip-version-check --target .deps/python aqtinstall==3.3.0
    Assert-FrameDeckCommand 'aqtinstall'
    $env:PYTHONPATH = "$PWD\.deps\python"
    python -m aqt install-qt windows desktop 6.8.3 win64_msvc2022_64 -O .deps/qt --archives qtbase qtdeclarative qtsvg qttools
    Assert-FrameDeckCommand 'Qt 6.8.3'
}
Get-FrameDeckSource KDE/mpvqt v1.2.1 8a4d1ae9d1a1c5c94cd96bccb5330b83c1704b99 .deps/mpvqt
Get-FrameDeckSource KDAB/cxx-qt-cmake 0.9.1 06a121ef560a0b368008ca3de35fb185fe91de21 .deps/cxxqtcmake
Get-FrameDeckSource corrosion-rs/corrosion v0.5.2 a1a1aaa057a5da656c06c3d8505b767a4e941709 .deps/corrosion
Get-FrameDeckDependency 'https://download.kde.org/stable/frameworks/6.15/extra-cmake-modules-6.15.0.tar.xz' .deps/ecm.tar.xz F7CD022095A9E6BDBE5897720A24BFDA81D211757B7C08B173061962BF2EE0B2
if (!(Test-Path .deps/extra-cmake-modules-6.15.0/CMakeLists.txt)) {
    python -c "import tarfile;tarfile.open('.deps/ecm.tar.xz').extractall('.deps',filter='data')"
    Assert-FrameDeckCommand 'ECM archive'
}
cmake -S .deps/extra-cmake-modules-6.15.0 -G Ninja -B .deps/ecm-build -DCMAKE_INSTALL_PREFIX="$PWD/.deps/prefix" -DBUILD_TESTING=OFF -DBUILD_DOC=OFF
Assert-FrameDeckCommand 'ECM configure'
cmake --install .deps/ecm-build
Assert-FrameDeckCommand 'ECM install'
Get-FrameDeckDependency 'https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z' .deps/mpv.7z 9F7CB0C52E4E1297AA5AB2E33FE59273B81646A8D93B9361042D8D4C875D3AF5
$upstream = 'https://raw.githubusercontent.com/mpv-player/mpv/afd386480c'
Get-FrameDeckDependency "$upstream/Copyright" .deps/mpv-Copyright.txt BFE9EE4CCEABCB8ECBFADF208D04156F73D801E6A57369A5606BB8341E204A23
Get-FrameDeckDependency "$upstream/LICENSE.GPL" .deps/mpv-LICENSE.GPL EDAEF632CBB643E4E7A221717A6C441A4C1A7C918E6E4D56DEBC3D8739B233F6
Get-FrameDeckDependency "$upstream/LICENSE.LGPL" .deps/mpv-LICENSE.LGPL 72B672113D642CBB8EF5DCC76938DB801983C56E50B1400AB930F1A64D6DC8D9
& "$env:ProgramFiles\7-Zip\7z.exe" x .deps/mpv.7z '-o.deps/mpv' -y
Assert-FrameDeckCommand 'libmpv archive'
$exports = dumpbin.exe /nologo /exports .deps/mpv/libmpv-2.dll | ForEach-Object { if ($_ -match '^\s+\d+\s+[0-9A-F]+\s+[0-9A-F]+\s+(mpv_\w+)') { $Matches[1] } }
if ($exports -notcontains 'mpv_create') { throw 'libmpv exports missing' }
@('LIBRARY libmpv-2.dll','EXPORTS') + $exports | Set-Content -Encoding ascii .deps/mpv/mpv.def
lib.exe /nologo /machine:x64 '/def:.deps/mpv/mpv.def' '/out:.deps/mpv/mpv.lib'
Assert-FrameDeckCommand 'MSVC import library'
& "$PSScriptRoot/mpvqt.ps1"
cargo fetch --locked --target x86_64-pc-windows-msvc
Assert-FrameDeckCommand 'Locked Rust dependencies'
