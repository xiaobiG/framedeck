# Standalone acceptance test. Use only a trusted local FrameDeck archive.
# Compatible with Windows PowerShell 5.1 and pwsh. No SDK, Python or system FFmpeg needed.
param([string]$Archive = "$PSScriptRoot/../out/FrameDeck-0.5.0-win64-portable.zip", [switch]$WebmSource)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = (Resolve-Path -LiteralPath $Archive).Path
$hash = (Get-FileHash -LiteralPath $zip).Hash
if ((Get-Content -LiteralPath "$zip.sha256" -First 1).Split(' ')[0] -ne $hash) { throw 'ZIP digest mismatch' }
$root = Join-Path $env:TEMP ('FD-' + [guid]::NewGuid().ToString('N').Substring(0,12))
$unzip = Join-Path $root ("Frame " + [char]0x7eff + [char]0x8272)
[IO.Compression.ZipFile]::ExtractToDirectory($zip, $unzip)
$pkg = Join-Path $unzip 'FrameDeck'
Write-Output "Test folder $root"
Write-Output "ZIP SHA256 $hash"
function Assert-FrameDeckTest([bool]$Condition, [string]$Description) {
    if (!$Condition) { throw "FAIL $Description" }
    Write-Output "PASS $Description"
}
function Test-PackageFiles {
    $paths = Get-Content -LiteralPath "$pkg/files.sha256"
    foreach ($line in $paths) {
        if ($line -notmatch '^([0-9A-F]{64})  ([^:]+)$' -or $Matches[2] -match '(^|/)\.\.(/|$)') { throw 'Invalid manifest line' }
        $name = $Matches[2]
        $digest = $Matches[1]
        if ((Get-FileHash -LiteralPath "$pkg/$name").Hash -ne $digest) { throw "File mismatch $name" }
    }
    Assert-FrameDeckTest ($paths.Count -gt 0) "Verified $($paths.Count) packaged files"
}
Test-PackageFiles
$unexpected = @(Get-ChildItem -LiteralPath $pkg -Recurse -File | Where-Object { $_.Name -match 'Qt6Test|qmldbg_|\.sqlite3|\.ini$|\.log$|\.part$|\.pdb$|\.(mp4|mkv|webm)$' })
Assert-FrameDeckTest (!$unexpected.Count -and !(Test-Path -LiteralPath "$pkg/Data")) 'No sessions, debug tools or user files'
$sampleDir = Join-Path $pkg ('Sample ' + [char]0x89c6 + [char]0x9891)
New-Item -ItemType Directory -Path $sampleDir,"$pkg/Result" | Out-Null
$sampleName = if ($WebmSource) { 'sample.webm' } else { 'sample.mp4' }
$encoding = if ($WebmSource) {
    @('-f','lavfi','-i','sine=frequency=880:sample_rate=48000:duration=16','-c:v','libvpx-vp9','-deadline','realtime','-cpu-used','8','-g','48','-c:a','libopus')
} else {
    @('-c:v','libx264','-preset','veryfast','-g','48','-sc_threshold','0','-an')
}
& "$pkg/Tools/ffmpeg.exe" -nostdin -v error -f lavfi -i 'testsrc2=size=480x270:rate=24:duration=16' @encoding -n "$sampleDir/$sampleName"
Assert-FrameDeckTest ($LASTEXITCODE -eq 0) 'Local FFmpeg generates fixture'
$sampleHash = (Get-FileHash -LiteralPath "$sampleDir/$sampleName").Hash
# Native Windows SQLite edits only the disposable copy, while FrameDeck is closed.
# This preselects the test output dir instead of driving a system file picker.
if (!('FrameDeckAcceptance' -as [type])) {
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class FrameDeckAcceptance {
    [DllImport("winsqlite3.dll", CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_open16([MarshalAs(UnmanagedType.LPWStr)] string path, out IntPtr db);
    [DllImport("winsqlite3.dll", CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_exec(IntPtr db, byte[] sql, IntPtr cb, IntPtr context, IntPtr error);
    [DllImport("winsqlite3.dll", CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_close(IntPtr db);
    public static void SetTestOutput(string path) {
        IntPtr db;
        if (sqlite3_open16(path,out db) != 0) throw new Exception("Open fixture DB");
        try {
            var sql = Encoding.UTF8.GetBytes("UPDATE settings SET output='@app/Result' WHERE id=1;\0");
            if (sqlite3_exec(db,sql,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero)!=0) throw new Exception("Update fixture DB");
        } finally { sqlite3_close(db); }
    }
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr window, int msg, int key, int flags);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    public static bool Press(IntPtr window, int key) {
        if (window == IntPtr.Zero) throw new Exception("No test window");
        SetForegroundWindow(window);
        System.Threading.Thread.Sleep(150);
        bool active = GetForegroundWindow() == window;
        if (!PostMessage(window,0x100,key,1) || !PostMessage(window,0x101,key,unchecked((int)0xc0000001)))
            throw new Exception("Could not send key to test window");
        return active;
    }
}
'@
}

function Start-TestWindow([string]$Label, [string]$Open = '', [string]$Expected = $sampleName) {
    $start = [Diagnostics.ProcessStartInfo]::new("$pkg/FrameDeck.exe")
    $start.WorkingDirectory = $root
    $start.UseShellExecute = $false
    $start.RedirectStandardError = $true
    $start.EnvironmentVariables['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
    $start.EnvironmentVariables['QT_FORCE_STDERR_LOGGING'] = '1'
    foreach ($key in @($start.EnvironmentVariables.Keys)) {
        if ($key -match '^(FRAMEDECK_|QML|QT_|MPV_|QMAKE)') { $start.EnvironmentVariables.Remove($key) }
    }
    if ($Open) { $start.Arguments = '"' + $Open + '"' }
    $p = [Diagnostics.Process]::Start($start)
    $err = $p.StandardError.ReadToEndAsync()
    $window = @{process=$p; stderr=$err; name=$Label}
    $deadline = [datetime]::UtcNow.AddSeconds(20)
    while (!$p.HasExited -and [datetime]::UtcNow -lt $deadline) {
        $p.Refresh()
        if ($p.MainWindowHandle -and $p.MainWindowTitle.Contains($Expected)) {
            Start-Sleep -Milliseconds 1250
            return $window
        }
        Start-Sleep -Milliseconds 150
    }
    if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() }
    throw "No $Label window ($($p.ExitCode)) $($err.Result)"
}
function Close-TestWindow($Window) {
    $proc = $Window.process
    if (!$proc.HasExited) { $null = $proc.CloseMainWindow() }
    if (!$proc.WaitForExit(15000)) { $proc.Kill(); throw 'Window failed to exit' }
    $log = $Window.stderr.Result
    $log | Set-Content -LiteralPath "$root/$($Window.name).log"
    if ($proc.ExitCode -ne 0 -or $log -match 'qrc:/|TypeError:|ReferenceError:|failed to load component') { throw "Unexpected $($Window.name) exit $($proc.ExitCode) $log" }
}
function Get-UserState {
    $paths = @("$env:LOCALAPPDATA/FrameDeck","$env:APPDATA/FrameDeck")
    $files = foreach ($path in $paths) {
        if (Test-Path -LiteralPath $path) {
            Get-ChildItem -LiteralPath $path -Recurse -File -Force | ForEach-Object { "$($_.FullName) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" }
        }
    }
    return ($files -join '|')
}
$before = Get-UserState
$first = Start-TestWindow 'Initial' $sampleDir
try {
    $modules = $first.process.Modules
    $required = 'vcruntime140.dll','vcruntime140_1.dll','msvcp140.dll','Qt6Core.dll','Qt6Quick.dll','libmpv-2.dll','MpvQt.dll','qwindows.dll'
    foreach ($dll in $required) {
        $mod = $modules | Where-Object ModuleName -EQ $dll | Select-Object -First 1
        Assert-FrameDeckTest ($mod -and $mod.FileName.StartsWith($pkg + '\',[StringComparison]::OrdinalIgnoreCase)) "Package-local $dll"
    }
    $second = Start-TestWindow 'Second' $sampleDir
    try {
        Assert-FrameDeckTest ($second.process.MainWindowTitle.Contains([string][char]0x4e34 + [char]0x65f6)) 'Second instance uses temporary mode'
    } finally { Close-TestWindow $second }
} finally { Close-TestWindow $first }
Assert-FrameDeckTest ((Test-Path -LiteralPath "$pkg/Data/library.sqlite3") -and (Test-Path -LiteralPath "$pkg/Data/preferences.ini") -and !(Test-Path -LiteralPath "$pkg/Data/.session.lock")) 'Created settings and SQLite next to EXE, lock released'
[FrameDeckAcceptance]::SetTestOutput("$pkg/Data/library.sqlite3")
$renamed = Join-Path $unzip ('Move ' + [char]0x8fc1 + [char]0x79fb)
[IO.Directory]::Move($pkg,$renamed)
$pkg = $renamed
$sampleDir = Join-Path $pkg (Split-Path -Leaf $sampleDir)
$moved = Start-TestWindow 'Moved'
try {
    Assert-FrameDeckTest ($moved.process.MainWindowTitle.Contains($sampleName)) 'Resume after moving the directory without passing any arguments'
    $lostFocus = $false
    foreach ($key in 0x47,0xdb,0xdd,0x74) {
        if (![FrameDeckAcceptance]::Press($moved.process.MainWindowHandle,$key)) { $lostFocus = $true }
        Start-Sleep -Milliseconds 600
    }
    $deadline = [datetime]::UtcNow.AddSeconds(22)
    do {
        Start-Sleep -Milliseconds 350
        $clips = @(Get-ChildItem -LiteralPath "$pkg/Result" -Filter '*.mp4')
    } until ($clips.Count -eq 2 -or [datetime]::UtcNow -ge $deadline)
    if ($clips.Count -ne 2 -and $lostFocus) { throw 'Test window lost focus. Repeat on an unlocked interactive desktop.' }
    if ($clips.Count -ne 2) { throw "Expected G and F5 exports after sending four shortcuts, found $($clips.Count)" }
    Write-Output 'PASS G and F5 create two distinct exports using only bundled tools'
    $durations = @()
    foreach ($clip in $clips) {
        $duration = & "$pkg/Tools/ffprobe.exe" -v error -show_entries format=duration -of default=nw=1:nk=1 $clip.FullName
        if ($LASTEXITCODE -ne 0) { throw 'Unreadable exported clip' }
        & "$pkg/Tools/ffmpeg.exe" -v error -nostdin -xerror -i $clip.FullName -f null -
        if ($LASTEXITCODE -ne 0) { throw 'Undecodable exported clip' }
        if ($WebmSource) {
            $codecs = & "$pkg/Tools/ffprobe.exe" -v error -show_entries stream=codec_name -of csv=p=0 $clip.FullName
            Assert-FrameDeckTest (($codecs -join ',') -eq 'h264,aac') "WebM to MP4 $codecs"
        }
        $durations += [double]$duration
    }
    Assert-FrameDeckTest (($durations | Measure-Object -Minimum).Minimum -lt 2 -and ($durations | Measure-Object -Maximum).Maximum -ge 3) "Decoded both outputs ($durations seconds)"
} finally { Close-TestWindow $moved }

$ini = Get-Item -LiteralPath "$pkg/Data/preferences.ini"
$db = Get-Item -LiteralPath "$pkg/Data/library.sqlite3"
$dbBefore = (Get-FileHash -LiteralPath $db.FullName).Hash
$iniBefore = (Get-FileHash -LiteralPath $ini.FullName).Hash
$ini.IsReadOnly = $true
try {
    $readonly = Start-TestWindow 'ReadOnly' $sampleDir
    try {
        Assert-FrameDeckTest ($readonly.process.MainWindowTitle.Contains([string][char]0x4e34 + [char]0x65f6)) 'Read-only settings switch to temporary mode'
    } finally { Close-TestWindow $readonly }
} finally { $ini.IsReadOnly = $false }
Assert-FrameDeckTest ($dbBefore -eq (Get-FileHash -LiteralPath $db.FullName).Hash -and $iniBefore -eq (Get-FileHash -LiteralPath $ini.FullName).Hash) 'Temporary session left persistent data unchanged'
$probe = "$pkg/Tools/ffprobe.exe"
[IO.File]::Move($probe,"$probe.disabled")
try {
    $missing = Start-TestWindow 'MissingTool'
    try {
        Assert-FrameDeckTest ($missing.process.MainWindowTitle.Contains([string][char]0x7f3a + [char]0x5931)) 'Missing tool warning'
        if (![FrameDeckAcceptance]::Press($missing.process.MainWindowHandle,0x47)) {
            throw 'Missing tool test lost focus. Repeat on an unlocked interactive desktop.'
        }
        Start-Sleep -Milliseconds 1500
        Assert-FrameDeckTest (@(Get-ChildItem -LiteralPath "$pkg/Result" -Filter '*.mp4').Count -eq 2) 'Incomplete bundle did not silently export'
    } finally { Close-TestWindow $missing }
} finally { [IO.File]::Move("$probe.disabled",$probe) }
Assert-FrameDeckTest ($sampleHash -eq (Get-FileHash -LiteralPath "$sampleDir/$sampleName").Hash) 'Source unchanged'
Assert-FrameDeckTest (!(Get-ChildItem -LiteralPath "$pkg/Result" -Force | Where-Object { $_.Name -match '\.part$|^\.framedeck-' })) 'No residual export work files'
Assert-FrameDeckTest ($before -eq (Get-UserState)) 'FrameDeck AppData files unchanged'
Test-PackageFiles
Write-Output "PASS ZIP acceptance $hash"
