param([switch]$Empty, [switch]$Large, [switch]$Staged, [string]$Name='FrameDeck')
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
if (!$Staged) { . "$PSScriptRoot/env.ps1" }
$folder = "$PWD/build/smoke-$(Get-Date -Format 'yyyyMMdd-HHmmss-fff')"
New-Item -ItemType Directory -Path $folder | Out-Null
$env:FRAMEDECK_SMOKE_DIR = $folder
$env:QT_FORCE_STDERR_LOGGING = '1'
$media = @()
if (!$Empty) {
    $avc = if ($Large) {'.deps/S0-4K-large.mp4'} else {'.deps/S0-4K-AVC.mp4'}
    $media = @($avc, '.deps/S0-4K-HEVC.mp4')
    foreach ($path in $media) {
        if (!(Test-Path $path)) { throw "Missing $path. Run scripts/test-media.ps1 first." }
    }
}
try {
    $program = if ($Staged) { "$PWD/out/$Name/FrameDeck.exe" } else { "$PWD/build/FrameDeck.exe" }
    $info = [System.Diagnostics.ProcessStartInfo]::new($program)
    $info.WorkingDirectory = $PWD.Path
    $info.UseShellExecute = $false
    $info.RedirectStandardError = $true
    if ($Staged) {
        $info.Environment['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
        foreach ($key in 'QT_PLUGIN_PATH','QML2_IMPORT_PATH','QML_IMPORT_PATH','QT_ROOT','QMAKE') {
            $info.Environment.Remove($key) | Out-Null
        }
    }
    foreach ($path in $media) { $info.ArgumentList.Add($path) }
    $process = [System.Diagnostics.Process]::Start($info)
    $stderr = $process.StandardError.ReadToEndAsync()
    if (!$process.WaitForExit(180000)) {
        $process.Kill($true)
        throw 'Smoke driver timed out. Rebuild with -Smoke.'
    }
    $stderr.Result | Set-Content -LiteralPath "$folder/qt.log"
    Write-Output $folder
    Get-Content -LiteralPath "$folder/qt.log" -Tail 20
    if (Test-Path "$folder/smoke.log") { Get-Content "$folder/smoke.log" -Tail 10 }
    if ($process.ExitCode -ne 0 -or !(Test-Path "$folder/smoke.log")) { throw "Smoke failed ($($process.ExitCode))" }
} finally {
    Remove-Item Env:\FRAMEDECK_SMOKE_DIR
}
