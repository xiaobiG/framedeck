"""Run the staged Windows editor with synthetic media and isolated data."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess as sp
import tempfile


root = Path(__file__).resolve().parents[1]
app = root / "out/FrameDeck-Test"
demo = app / "Tools/FrameDeck-demo.mp4"
ffmpeg = app / "Tools/ffmpeg.exe"
ffprobe = app / "Tools/ffprobe.exe"


def require(condition, message):
    if not condition:
        raise SystemExit(message)
    print("PASS", message, flush=True)


def run(folder, phase, *files):
    folder.mkdir(exist_ok=True)
    env = dict(os.environ, FRAMEDECK_SMOKE_DIR=str(folder), FRAMEDECK_LIBRARY_TEST=phase,
               QT_FORCE_STDERR_LOGGING="1", PATH=os.environ["SystemRoot"] + r"\System32")
    for key in ("QML_IMPORT_PATH", "QML2_IMPORT_PATH", "QT_PLUGIN_PATH", "QT_ROOT", "QMAKE"):
        env.pop(key, None)
    result = sp.run([app / "FrameDeck.exe", *files], env=env, cwd=folder, timeout=75, stderr=sp.PIPE)
    (folder / (phase + "-qt.log")).write_bytes(result.stderr)
    log = folder / (phase + ".log")
    text = log.read_text("utf-8") if log.exists() else ""
    print(text, end="")
    if result.returncode or "PASS " not in text or b"qrc:/" in result.stderr:
        raise SystemExit(f"{phase}: {result.returncode}\n{result.stderr.decode('utf8', 'replace')}")


def media(*args):
    sp.run([ffmpeg, "-nostdin", "-v", "error", "-n", *args], timeout=60, check=True)


def switching(work):
    second = work / "第二段 有声.mp4"
    silent = work / "竖屏 无声.mp4"
    media("-i", demo, "-t", "8", "-c", "copy", second)
    media("-i", demo, "-t", "6", "-an", "-vf", "scale=640:360,transpose=clock",
          "-c:v", "libx264", "-preset", "veryfast", silent)
    run(work, "win-switch", demo, second, silent)


def timeline(work):
    silent = work / "无声.mp4"
    media("-i", demo, "-an", "-vf", "select='if(between(n,48,112),not(mod(n,2)),1)'",
          "-fps_mode", "vfr", "-c:v", "libx264", "-threads:v", "3", "-preset", "veryfast", silent)
    run(work, "win-demo")
    run(work, "win-silent", silent)
    long_clip = work / "分散取帧 测试.mp4"
    media("-stream_loop", "2", "-i", demo, "-c", "copy", long_clip)
    run(work / "sparse", "win-preview", long_clip)
    media("-f", "lavfi", "-i", "anullsrc=r=12000:cl=mono:d=3599[a];"
          "sine=sample_rate=12000:duration=1[b];[a][b]concat=n=2:v=0:a=1", "-c:a", "flac", work / "一小时.flac")
    media("-i", demo, "-itsoffset", "2", "-f", "lavfi", "-i", "sine=frequency=540:sample_rate=12000:duration=10",
          "-map", "0:v", "-map", "0:a", "-map", "1:a", "-c", "copy", "-c:a:1", "flac", work / "双轨.mkv")
    run(work, "win-envelope")


def preferences(work):
    out = work / "保存 目标"
    out.mkdir()
    (work / "preferences.ini").write_text("[General]\noutput=0\nhardware=false\n", encoding="utf8")
    for phase in ("write", "read", "zero"):
        run(work, "win-pref-" + phase)
    require(hashlib.sha256(demo.read_bytes()).digest() == hashlib.sha256((out / demo.name).read_bytes()).digest(),
            "F4 identical copy")
    durations = []
    for path in out.glob("*.mp4"):
        if path.name == demo.name:
            continue
        streams = json.loads(sp.check_output([ffprobe, "-v", "error", "-show_streams", "-of", "json", path]))["streams"]
        require([s["codec_type"] for s in streams] == ["video", "audio"] and streams[0]["avg_frame_rate"] == "24/1",
                "original rate and audio track")
        durations.append(int(streams[0]["nb_frames"]))
        pcm = sp.check_output([ffmpeg, "-v", "error", "-i", path, "-map", "0:a", "-f", "s16le", "-"])
        require(any(pcm), "export retains non-silent audio")
    require(len(durations) == 2 and min(durations) == 72, "three-second selection contains 72 frames")
    (work / "preferences.ini").write_text("[General]\nvolume=200\nmuted=bad\nspeed=-1\nwindowsAutoCheck=bad\n")
    run(work, "win-pref-corrupt")


def updates(work):
    run(work, "win-updates-write")
    run(work, "win-updates-read")
    if args.online:
        run(work, "win-updates-online")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    cases = (switching, timeline, preferences, updates)
    parser.add_argument("--only", choices=[case.__name__ for case in cases])
    parser.add_argument("--online", action="store_true", help="Also exercise manual GitHub check")
    args = parser.parse_args()
    base = Path(tempfile.mkdtemp(prefix="editor-", dir=root / "build"))
    print(base, flush=True)
    for case in cases:
        if args.only and args.only != case.__name__:
            continue
        path = base / case.__name__
        path.mkdir()
        case(path)
