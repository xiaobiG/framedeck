param([switch]$Smoke, [string]$MediaBin)
. "$PSScriptRoot/env.ps1"
if (!$MediaBin) { $MediaBin = $env:FRAMEDECK_MEDIA_BIN }
$deps = "$PWD/.deps"
# The CXX-Qt translation units built by Cargo do not inherit Qt's release
# definitions from CMake. Align them so header diagnostics omit absolute paths.
$env:CXXFLAGS_x86_64_pc_windows_msvc = '/DNDEBUG /DQT_NO_DEBUG /DQT_NO_MESSAGELOGCONTEXT'
New-Item -ItemType Directory -Force -Path build | Out-Null
& "$PSScriptRoot/icon.ps1"
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release `
    -DLibmpv_INCLUDE_DIRS="$deps/mpv/include" -DLibmpv_LIBRARIES="$deps/mpv/mpv.lib" `
    -DFETCHCONTENT_SOURCE_DIR_CXXQT="$deps/cxxqtcmake" -DFETCHCONTENT_SOURCE_DIR_CORROSION="$deps/corrosion" `
    -DFRAMEDECK_SMOKE:BOOL="$Smoke"
Assert-FrameDeckCommand 'CMake configure'
cmake --build build -j 6
Assert-FrameDeckCommand 'FrameDeck build'
& "$PSScriptRoot/media-tools.ps1" -Destination "$PWD/build/Tools" -Source $MediaBin
python -B "$PSScriptRoot/practice_clip.py"
Assert-FrameDeckCommand 'Generate practice clip'
