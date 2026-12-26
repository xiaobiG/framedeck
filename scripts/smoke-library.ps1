param([switch]$Staged, [string]$Name='FrameDeck', [switch]$TasksOnly, [switch]$PrecisionOnly, [switch]$FormatsOnly)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
if (!$Staged) { . "$PSScriptRoot/env.ps1" }
$folder = "$PWD/build/library-$(Get-Date -Format 'yyyyMMdd-HHmmss-fff')"
New-Item -ItemType Directory -Path $folder | Out-Null
Write-Output $folder
$media = "$folder/素材 库"
$output = "$folder/保存 目标"
$sample = "$folder/fixture.mp4"
ffmpeg -nostdin -loglevel error -f lavfi -i 'testsrc2=size=640x360:rate=24:duration=12' -c:v libx264 -preset veryfast -g 48 -keyint_min 48 -sc_threshold 0 -bf 3 -an -n $sample
if ($LASTEXITCODE -ne 0) { throw "Synthetic video creation failed" }
foreach ($relative in '素材 库/01 中文/同名.mp4','素材 库/02 第二组/同名.mp4','临时 A/同名.mp4','临时 B/同名.mp4','素材 库/.ignore.mp4','素材 库/.隐藏/遗漏.mp4','素材 库/__MACOSX/hidden.mp4','过期结果/wrong.mp4','.ignore.mp4') {
    $dest = "$folder/$relative"
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dest) | Out-Null
    Copy-Item -LiteralPath $sample -Destination $dest
}
New-Item -ItemType Directory -Path $output,"$folder/空目录" | Out-Null
New-Item -ItemType File -Path "$media/empty.mp4","$media/Thumbs.db" | Out-Null

function Invoke-LibraryWindow([string]$phase) {
    $program = if ($Staged) { "$PWD/out/$Name/FrameDeck.exe" } else { "$PWD/build/FrameDeck.exe" }
    $info = [System.Diagnostics.ProcessStartInfo]::new($program)
    $info.WorkingDirectory = $PWD.Path
    $info.UseShellExecute = $false
    $info.RedirectStandardError = $true
    $info.Environment['FRAMEDECK_SMOKE_DIR'] = $folder
    $info.Environment['FRAMEDECK_LIBRARY_TEST'] = $phase
    $info.Environment['QT_FORCE_STDERR_LOGGING'] = '1'
    if ($Staged) {
        $info.Environment['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
        foreach ($key in 'QT_PLUGIN_PATH','QML2_IMPORT_PATH','QML_IMPORT_PATH','QT_ROOT','QMAKE') {
            $info.Environment.Remove($key) | Out-Null
        }
    }
    if ($phase -eq 'command') { $info.ArgumentList.Add("$folder/临时 B/同名.mp4") }
    if ($phase -eq 'many') { $info.ArgumentList.Add("$folder/多批次") }
    $process = [System.Diagnostics.Process]::Start($info)
    $stderr = $process.StandardError.ReadToEndAsync()
    if ($phase -eq 'tasks') {
        # Stop only this isolated smoke process once its pending decision is journaled.
        $deadline = [DateTime]::UtcNow.AddSeconds(55)
        while (!$process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
            if (Test-Path -LiteralPath "$folder/ready-to-interrupt") {
                $process.Kill($true)
                break
            }
            Start-Sleep -Milliseconds 50
        }
    }
    if (!$process.WaitForExit(60000)) {
        $process.Kill($true)
        throw "Timed out in $phase. Rebuild with -Smoke."
    }
    $stderr.Result | Set-Content -LiteralPath "$folder/$phase-qt.log"
    Get-Content "$folder/$phase-qt.log" | Select-Object -Unique -Last 10
    if ($stderr.Result -match 'qrc:/|TypeError:|ReferenceError:') { throw "Qt error in $phase" }
    if (Test-Path "$folder/$phase.log") { Get-Content "$folder/$phase.log" }
    if ($phase -eq 'tasks' -and (Test-Path -LiteralPath "$folder/ready-to-interrupt") -and $process.ExitCode -ne 0) {
        Write-Output 'PASS interrupted test process while awaiting choice'
    } elseif ($process.ExitCode -ne 0 -or !(Test-Path "$folder/$phase.log") -or $phase -eq 'tasks') {
        throw "$phase failed ($($process.ExitCode))"
    }
}

if ($FormatsOnly) {
    ffmpeg -nostdin -v error -f lavfi -i "testsrc2=size=320x180:rate=24:duration=10" -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=10" -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -g 48 -c:a libopus -n "$folder/网络样片.webm"
    if ($LASTEXITCODE -ne 0) { throw 'WebM fixture failed' }
    "1`r`n00:00:00,100 --> 00:00:09,500`r`nSubtitle" | Set-Content -Encoding utf8 "$folder/demo.srt"
    ffmpeg -nostdin -v error -i $sample -f lavfi -i "sine=frequency=440:duration=12" -f lavfi -i "sine=frequency=880:duration=12" -i "$folder/demo.srt" -map 0:v -map 1:a -map 2:a -map 3:s -metadata:s:a:0 title=First -metadata:s:a:1 title=Second -disposition:a:0 0 -disposition:a:1 default -c:v copy -c:a aac -c:s srt -n "$folder/多音轨.mkv"
    if ($LASTEXITCODE -ne 0) { throw 'Multi-track fixture failed' }
    Invoke-LibraryWindow 'formats'
    Invoke-LibraryWindow 'format-restore'
    @'
import subprocess as sp, json, pathlib, sys, array
root = pathlib.Path(sys.argv[1])
files = list(root.iterdir())
assert len(files) == 5, files
for path in files:
    data = json.loads(sp.check_output(["ffprobe","-v","error","-show_streams","-count_frames","-of","json",path]))
    v, a = data["streams"]
    if path.suffix == ".mp4":
        assert (v["codec_name"],a["codec_name"]) == ("h264","aac"),path
        assert int(v["nb_read_frames"]) in (24,120),path
    elif path.suffix == ".webm":
        assert (v["codec_name"],a["codec_name"]) == ("vp9","opus")
    else:
        assert path.suffix == ".mkv" and int(v["nb_read_frames"]) == 24
        pcm = array.array("h", sp.check_output(["ffmpeg","-v","error","-i",path,"-map","0:a","-ac","1","-ar","48000","-f","s16le","-"]))
        # Count 0.8s in the middle, excluding AAC encoder delay and padding.
        active = pcm[4800:43200]
        crossings = sum(x < 0 <= y for x,y in zip(active,active[1:]))
        assert len(active)==38400 and abs(crossings-704)<=2, crossings
        print("PASS second audio track, no embedded subtitle",crossings)
    print("PASS",path.name,v["codec_name"],a["codec_name"],v["nb_read_frames"])
'@ | python - $output
    if ($LASTEXITCODE -ne 0) { throw 'Format UI output failed' }
    return
}
if ($PrecisionOnly) {
    $clip = "$folder/帧号 样本.mp4"
    $counter = "drawtext=fontfile='C\:/Windows/Fonts/consola.ttf':text='%{n}':fontsize=85:fontcolor=white:box=1:boxcolor=black@0.85:x=(w-tw)/2:y=(h-th)/2"
    ffmpeg -nostdin -loglevel error -f lavfi -i 'testsrc2=size=640x360:rate=24:duration=12' -f lavfi -i 'sine=frequency=440:sample_rate=48000:duration=12' -vf $counter -c:v libx264 -preset veryfast -g 288 -keyint_min 288 -sc_threshold 0 -bf 3 -c:a aac -n $clip
    if ($LASTEXITCODE -ne 0) { throw "Frame counter creation failed" }
    ffmpeg -nostdin -loglevel error -i $clip -an -vf 'select=lt(n\,48)+not(mod(n\,2))' -fps_mode passthrough -c:v libx264 -preset veryfast -bf 0 -n "$folder/变帧率.mp4"
    if ($LASTEXITCODE -ne 0) { throw "VFR sample creation failed" }
    Invoke-LibraryWindow 'precision'
    Invoke-LibraryWindow 'gestures'
    ffmpeg -nostdin -loglevel error -f lavfi -i 'testsrc2=size=640x360:rate=24:duration=4' -vf 'setparams=range=limited:color_primaries=bt709:color_trc=bt709:colorspace=bt709,zscale=t=linear:npl=150,format=gbrpf32le,zscale=p=bt2020:t=smpte2084:m=bt2020nc:r=tv:npl=150,format=yuv420p10le' -pix_fmt yuv420p10le -c:v libx265 -x265-params 'log-level=error:pools=2:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,50):max-cll=1000,400' -color_trc smpte2084 -color_primaries bt2020 -colorspace bt2020nc -color_range tv -n "$folder/高动态.mp4"
    if ($LASTEXITCODE -ne 0) { throw "HDR sample creation failed" }
    Invoke-LibraryWindow 'smart'
    @'
import subprocess as sp, json, pathlib, sys, array
root = pathlib.Path(sys.argv[1])
files = list((root / "保存 目标").glob("*.mp4"))
assert len(files) == 1 and not list(root.rglob("*.part")), files
def stream(file):
    return json.loads(sp.check_output(["ffprobe","-v","error","-of","json","-show_streams",file]))["streams"][0]
pq = stream(root / "成品" / "高动态_00-00-00.500_00-00-01.500.mp4")
sdr = stream(root / "成品" / "高动态_00-00-00.500_00-00-01.500-2.mp4")
assert (pq["codec_name"],pq["pix_fmt"],pq["color_transfer"]) == ("hevc","yuv420p10le","smpte2084")
assert (sdr["codec_name"],sdr["pix_fmt"],sdr["color_transfer"]) == ("h264","yuv420p","bt709")
print("PASS PQ preserved and SDR preset selected from desktop")
shot = root / "成品" / "高动态_00-00-01.000.png"
colors = sp.check_output(["ffmpeg","-v","error","-i",shot,"-pix_fmt","rgb24","-f","rawvideo","-"])
assert len(colors)==640*360*3
for i,x in enumerate((50,150,370)):
    p = (320*640+x)*3
    rgb = colors[p:p+3]
    assert rgb[i] > 120 and all(rgb[j] < 100 for j in range(3) if j!=i), list(rgb)
print("PASS mapped PQ screenshot primary colors and dimensions")
movie = files[0]
tracks = json.loads(sp.check_output(["ffprobe", "-v", "error", "-of", "json", "-show_streams", movie]))["streams"]
assert [t["codec_name"] for t in tracks] == ["h264","aac"]
assert int(tracks[0]["nb_frames"]) == 24 and abs(float(tracks[0]["duration"]) - 1) < .001
pcm = array.array("h", sp.check_output(["ffmpeg","-v","error","-i",movie,"-map","0:a","-f","s16le","-"]))
assert abs(len(pcm) - 48000) < 1024 and max(pcm) > 3000
def frames(file, a, b):
    return sp.check_output(["ffmpeg","-v","error","-i",file,"-vf",f"trim=start_frame={a}:end_frame={b},crop=140:100:250:130","-fps_mode","passthrough","-pix_fmt","gray","-f","rawvideo","-"])
src = frames(root / "帧号 样本.mp4", 78, 102)
dst = frames(movie, 0, 24)
assert len(src) == len(dst) == 24 * 14000
assert max(sum(abs(x-y) for x,y in zip(src[n:n+14000], dst[n:n+14000]))/14000 for n in range(0,len(src),14000)) < 3
print("PASS actual frames 78 to 101 inclusive, 24 frames, 1s, audio intact")
'@ | python - $folder
    if ($LASTEXITCODE -ne 0) { throw "Precise output validation failed" }
    return
}

if ($TasksOnly) {
    $longDir="$folder/任务素材/01 样本"
    New-Item -ItemType Directory -Path $longDir,"$folder/新目标" | Out-Null
    ffmpeg -nostdin -loglevel error -f lavfi -i 'testsrc2=size=640x360:rate=24:duration=48' -f lavfi -i 'sine=frequency=440:sample_rate=48000:duration=48' -c:v libx264 -preset veryfast -g 480 -keyint_min 480 -sc_threshold 0 -bf 3 -c:a aac -n "$longDir/01 长间隔.mp4"
    if ($LASTEXITCODE -ne 0) { throw "Long GOP sample creation failed" }
    Copy-Item -LiteralPath $sample -Destination "$longDir/02 常规.mp4"
    Invoke-LibraryWindow 'tasks'
    Invoke-LibraryWindow 'recover'
    Invoke-LibraryWindow 'cancelExit'
    Invoke-LibraryWindow 'waitExit'
    @'
import sqlite3, sys, pathlib
p=pathlib.Path(sys.argv[1])
with sqlite3.connect(p/"library.sqlite3") as db:
    assert db.execute("select count(*) from unfinished").fetchone()[0] == 0
    assert db.execute("pragma integrity_check").fetchone()[0] == "ok"
assert not list(p.rglob("*.part"))
assert len(list((p/"\u65b0\u76ee\u6807").glob("*.mp4"))) == 2
print("PASS no stale journals or temporary outputs")
'@ | python - $folder
    if ($LASTEXITCODE -ne 0) { throw "Task cleanup failed" }
    return
}

Invoke-LibraryWindow 'browse'
Invoke-LibraryWindow 'resume'
Invoke-LibraryWindow 'command'
$checkDatabase = @'
import sqlite3, sys
from pathlib import Path
db = Path(sys.argv[1]) / "library.sqlite3"
with sqlite3.connect(db) as con:
    assert con.execute("pragma integrity_check").fetchone()[0] == "ok"
    marks = con.execute("select path, millis, paused, mode from bookmarks").fetchall()
    assert len(marks)==1 and abs(marks[0][1]-6250)<60 and marks[0][2:]==(1,1),marks
    assert "\u4e34\u65f6 ".encode() not in db.read_bytes()
    print("PASS SQLite integrity, bookmark and temporary path isolation")
'@
$checkDatabase | python - $folder
if ($LASTEXITCODE -ne 0) { throw "SQLite verification failed" }
# Only the first and last entries will be played. The rest exercise metadata scanning.
$many = "$folder/多批次"
New-Item -ItemType Directory -Path $many | Out-Null
Copy-Item -LiteralPath $sample -Destination "$many/000.mp4"
foreach ($i in 1..128) {
    [IO.File]::WriteAllText(("$many/{0:D3}.mp4" -f $i), 'entry')
}
Copy-Item -LiteralPath $sample -Destination "$many/129.mp4"
Invoke-LibraryWindow 'many'
# Rename only synthetic fixtures created in the unique test directory above.
Rename-Item -LiteralPath "$media/02 第二组/同名.mp4" -NewName 'moved.bak'
Invoke-LibraryWindow 'removed'
Rename-Item -LiteralPath $media -NewName 'moved-source'
Rename-Item -LiteralPath $output -NewName 'moved-output'
Invoke-LibraryWindow 'missing'
