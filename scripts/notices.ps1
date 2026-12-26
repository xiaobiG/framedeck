# Build-time inventory. Do not ship local filesystem paths from cargo metadata.
param([Parameter(Mandatory)][string]$Dest, [Parameter(Mandatory)][string]$MediaBin)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Path $Dest | Out-Null
Copy-Item -LiteralPath 'packaging/NOTICE.txt','scripts/mpvqt.ps1','.deps/mpv-Copyright.txt','.deps/mpv-LICENSE.GPL','.deps/mpv-LICENSE.LGPL' -Destination $Dest
Copy-Item -Path '.deps/mpvqt-local/LICENSES/*.txt' -Destination $Dest
[IO.Compression.ZipFile]::CreateFromDirectory("$PWD/.deps/mpvqt-local", "$Dest/MpvQt-source.zip")
$dist = Split-Path -Parent $MediaBin
if ((Get-FileHash -LiteralPath "$dist/LICENSE").Hash -ne '8CEB4B9EE5ADEDDE47B31E975C1D90C73AD27B6B165A1DCD80C7C545EB65B903' -or
    (Get-FileHash -LiteralPath "$dist/README.txt").Hash -ne '96F5EF8A8C1D4BC224E3E317FBC4816212310A7752B2C8CBC2D8032C0F17A8BD') {
    throw 'Expected the original media distribution including LICENSE and README.txt next to bin.'
}
Copy-Item -LiteralPath "$dist/LICENSE" -Destination "$Dest/FFmpeg-LICENSE.txt"
Copy-Item -LiteralPath "$dist/README.txt" -Destination "$Dest/FFmpeg-build.txt"
$modules = foreach ($module in 'qtbase','qtdeclarative','qtsvg') {
    $doc = Get-Content "$env:QT_ROOT/sbom/$module-6.8.3.spdx.json" -Raw | ConvertFrom-Json
    $doc.packages | Select-Object @{Name='module';Expression={$module}},name,versionInfo,licenseDeclared,copyrightText,downloadLocation
}
$modules | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$Dest/Qt-components.json"

$rust = (rustc --print sysroot).Trim()
Assert-FrameDeckCommand 'Rust sysroot'
$docs = "$rust/share/doc/rust"
Copy-Item -LiteralPath "$docs/licenses/GPL-3.0-or-later.txt","$docs/licenses/GPL-2.0-only.txt" -Destination $Dest
$meta = cargo metadata --format-version 1 --locked --offline --filter-platform x86_64-pc-windows-msvc
Assert-FrameDeckCommand 'Cargo inventory'
$packages = ($meta | ConvertFrom-Json).packages | Where-Object source | Sort-Object name,version
$archive = [IO.Compression.ZipFile]::Open("$Dest/Rust-notices.zip", 'Create')
try {
    $files = @((Get-Item -LiteralPath "$docs/COPYRIGHT-library.html")) + @(Get-ChildItem -File -LiteralPath "$docs/licenses")
    foreach ($file in $files) {
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file.FullName, "rust/$($file.Name)") | Out-Null
    }
    $index = foreach ($p in $packages) {
        $path = Split-Path -Parent $p.manifest_path
        $files = @(Get-ChildItem -File -LiteralPath $path | Where-Object Name -Match '^(LICENSE|LICENCE|COPYING|NOTICE|UNLICENSE|AUTHORS)')
        foreach ($file in $files) {
            $name = "$($p.name)-$($p.version)/$($file.Name)"
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file.FullName, $name) | Out-Null
        }
        [ordered]@{ name=$p.name; version=$p.version; license=$p.license; authors=$p.authors; repository=$p.repository; notices=@($files.Name) }
    }
    $index | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$Dest/Rust-packages.json"
} finally {
    $archive.Dispose()
}
