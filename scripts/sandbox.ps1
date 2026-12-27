# Generate an optional, machine-local offline test. Never map the project or a user's Data directory.
param([string]$Archive)
$ErrorActionPreference = 'Stop'
if (!$Archive) {
    $project = Get-Content -LiteralPath "$PSScriptRoot/../CMakeLists.txt" -Raw
    $version = [regex]::Match($project, 'project\(FrameDeck VERSION (\d+\.\d+\.\d+) ').Groups[1].Value
    if (!$version) { throw 'Unable to determine the FrameDeck version, pass -Archive explicitly.' }
    $Archive = "$PSScriptRoot/../out/FrameDeck-$version-win64-portable.zip"
}
$zip = (Resolve-Path -LiteralPath $Archive).Path
$dir = Split-Path -Parent $zip
$folder = Join-Path $dir ("sandbox-" + [guid]::NewGuid().ToString('N').Substring(0,12))
New-Item -ItemType Directory -Path $folder | Out-Null
Copy-Item -LiteralPath "$PSScriptRoot/test-portable.ps1" -Destination $folder
Copy-Item -LiteralPath $zip -Destination "$folder/FrameDeck.zip"
Copy-Item -LiteralPath "$zip.sha256" -Destination "$folder/FrameDeck.zip.sha256"
$hostPath = [Security.SecurityElement]::Escape($folder)
$xml = @"
<Configuration>
  <Networking>Disable</Networking>
  <vGPU>Enable</vGPU>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <MappedFolders>
    <MappedFolder>
      <HostFolder>$hostPath</HostFolder>
      <SandboxFolder>C:\FDTest</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
  </MappedFolders>
  <LogonCommand>
    <Command>powershell.exe -NoProfile -NoExit -File C:\FDTest\test-portable.ps1 -Archive C:\FDTest\FrameDeck.zip</Command>
  </LogonCommand>
</Configuration>
"@
$target = "$dir/FrameDeck-Offline-Test.wsb"
$xml | Set-Content -LiteralPath $target -Encoding utf8
Write-Output "Optional Windows Sandbox test $target"
