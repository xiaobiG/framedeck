# Build from a clean snapshot. The portable player must not read the host's mpvqt.conf.
if (!(Get-Command Assert-FrameDeckCommand -ErrorAction SilentlyContinue)) { . "$PSScriptRoot/env.ps1" }
$ErrorActionPreference = 'Stop'
$rev = '8a4d1ae9d1a1c5c94cd96bccb5330b83c1704b99'
$src = '.deps/mpvqt-local'
$tar = "$PWD/.deps/mpvqt-local.tar"
git -C .deps/mpvqt archive --format=tar -o $tar $rev
Assert-FrameDeckCommand 'MpvQt sources'
New-Item -ItemType Directory -Force -Path $src | Out-Null
tar.exe -xf $tar -C $src
Assert-FrameDeckCommand 'MpvQt unpack'
$controller = "$src/src/mpvcontroller.cpp"
$text = Get-Content -Raw -Encoding utf8 -LiteralPath $controller
$patched = $text -replace '(?ms)^    QString configPath = QStandardPaths::writableLocation.+?setProperty\(QStringLiteral\("include"\), configPath\);', '    // FrameDeck: ignore host settings in standalone builds.'
if ($text -eq $patched) { throw 'Unexpected MpvQt initialization code' }
Set-Content -LiteralPath $controller -Value $patched -Encoding utf8NoBOM -NoNewline
# Qt 6.8 lacks the static logging macro used by MpvQt 1.2.1.
cmake -G Ninja -S $src -B .deps/mpvqt-local-build -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PWD/.deps/prefix" -DLibmpv_INCLUDE_DIRS="$PWD/.deps/mpv/include" -DLibmpv_LIBRARIES="$PWD/.deps/mpv/mpv.lib" -DBUILD_TESTING=OFF -DCMAKE_CXX_SCAN_FOR_MODULES=OFF "-DCMAKE_CXX_FLAGS=/D Q_STATIC_LOGGING_CATEGORY=Q_LOGGING_CATEGORY"
Assert-FrameDeckCommand 'MpvQt configure'
cmake --build .deps/mpvqt-local-build --target install -j 4
Assert-FrameDeckCommand 'MpvQt install'
