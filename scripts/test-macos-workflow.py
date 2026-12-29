"""Run the macOS editor against numbered synthetic clips and an isolated library."""
import argparse
import array
import hashlib
import json
import os
from pathlib import Path
import subprocess as sp
import sqlite3
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]


def require(ok, message):
    if not ok:
        raise SystemExit(message)
    print("PASS", message, flush=True)


def fixture(ffmpeg, movie, frequency):
    movie.parent.mkdir(parents=True)
    # Nine high-contrast bits identify every frame independently of timestamps.
    filters = ["testsrc2=size=640x360:rate=24:duration=12",
               "drawbox=x=32:y=32:w=576:h=32:color=black:t=fill"]
    for bit in range(9):
        filters.append(f"drawbox=x={32+bit*64}:y=32:w=64:h=32:color=white:t=fill:"
                       f"enable='bitand(n,{1 << bit})'")
    sp.run([ffmpeg, "-nostdin", "-v", "error", "-n", "-f", "lavfi", "-i", ",".join(filters),
            "-f", "lavfi", "-i", f"sine=frequency={frequency}:sample_rate=48000:duration=12,volume=0.1",
            "-c:v", "libx264", "-preset", "veryfast", "-threads:v", "3", "-g", "288",
            "-sc_threshold", "0", "-bf", "3", "-c:a", "aac", "-b:a", "128k", movie],
           timeout=45, check=True)


def launch(app, work, phase, marker, *args):
    # Launch behind the active application. Logging and assertions come from
    # our own Qt window because open does not return the launched app's status.
    console = work / (phase + "-console.log")
    cmd = ["/usr/bin/open", "-n", "-g", "-W", "-a", str(app), "--stderr", str(console)]
    for key, value in {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
                       "FRAMEDECK_SMOKE_DIR": work, "FRAMEDECK_DATA_DIR": work,
                       "FRAMEDECK_LIBRARY_TEST": phase}.items():
        cmd += ["--env", f"{key}={value}"]
    sp.run([*cmd, *args], timeout=90, check=True)
    path = work / (phase + ".log")
    log = path.read_text() if path.exists() else ""
    print(log, flush=True)
    if marker not in log or "FAIL " in log:
        details = console.read_text()[-1800:] if console.exists() else ""
        raise SystemExit(f"{phase} did not complete: {details}")
    if console.exists():
        for line in console.read_text().splitlines():
            if "qrc:/" in line or "Binding loop" in line:
                raise SystemExit(f"{phase} QML error: {line}")


def digest(path):
    return hashlib.sha256(path.read_bytes()).digest()


def validate(ffmpeg, path, count, frequency=None):
    streams = json.loads(sp.check_output([
        ffmpeg.with_name("ffprobe"), "-v", "error", "-show_streams", "-of", "json", path],
        timeout=30))["streams"]
    video = streams[0]
    require((video["width"], video["height"]) == (640, 360), f"{path.name} source resolution")
    base = [ffmpeg, "-nostdin", "-v", "error", "-xerror", "-i", path]
    strip = sp.check_output([*base, "-map", "0:v", "-vf", "crop=576:2:32:48",
                             "-fps_mode", "passthrough", "-pix_fmt", "gray", "-f", "rawvideo", "-"],
                            timeout=45)
    require(len(strip) == 1152*count, f"{path.name} decoded {count} frames")
    ids = [sum((strip[start+bit*64+32] > 128) << bit for bit in range(9))
           for start in range(0, len(strip), 1152)]
    expected = [150] if frequency is None else list(range(78, 78+count))
    require(ids == expected, f"{path.name} frames {expected[0]}..{expected[-1]}")
    if frequency is None:
        return
    require([s["codec_name"] for s in streams] == ["h264", "aac"] and
            abs(float(video["duration"]) - count/24) < .001 and streams[1]["sample_rate"] == "48000",
            "H.264 + AAC, duration and sample rate")
    pcm = array.array("h", sp.check_output(
        [*base, "-map", "0:a:0", "-ac", "1", "-f", "s16le", "-"], timeout=45))
    middle = pcm[4800:-4800]
    crossings = sum(x <= 0 < y for x, y in zip(middle, middle[1:]))
    require(abs(len(pcm) - count*2000) < 1024 and max(middle) > 250 and
            abs(crossings*48000/len(middle) - frequency) < 4, f"original audio {frequency} Hz")


def check_results(ffmpeg, work, second, output):
    target = output / "02 第二组"
    validate(ffmpeg, work / "Clips/01 中文/同名_00-00-03.250_00-00-08.250.mp4", 120, 440)
    validate(ffmpeg, target / "同名_00-00-03.250_00-00-04.250.mp4", 24, 880)
    require(digest(second) == digest(target / "同名.mp4") == digest(target / "同名-2.mp4"),
            "both copies are byte-identical to the selected video")
    for suffix in [".jpg", " (1).jpg", ".png"]:
        validate(ffmpeg, output / ("同名_00-00-06.250" + suffix), 1)
    png = work / "clipboard.png"
    require(digest(png) == digest(output / "同名_00-00-06.250.png"), "clipboard image is saved PNG")
    # Exercise AppKit paste without reading or replacing the general pasteboard.
    size = sp.check_output(["/usr/bin/osascript", "-l", "JavaScript", "-", png], text=True,
                           timeout=15, input="""
        ObjC.import("AppKit");
        function run(argv) {
            const pb = $.NSPasteboard.pasteboardWithUniqueName;
            try {
                pb.clearContents;
                const data = $.NSData.dataWithContentsOfFile(argv[0]);
                if (!pb.setDataForType(data, $.NSPasteboardTypePNG)) throw Error("PNG write");
                const image = $.NSImage.alloc.initWithPasteboard(pb);
                return [image.size.width, image.size.height].join("x");
            } finally { pb.releaseGlobally; }
        }
    """)
    require(size.strip() == "640x360", "AppKit reads the isolated pasteboard")
    require("PASS second instance uses temporary storage" in (work / "mac-locked.log").read_text(),
            "second instance uses temporary storage")
    require(not list(work.rglob("*.part")) and not list(work.rglob(".framedeck-*")),
            "no partial outputs")
    with sqlite3.connect((work / "library.sqlite3").as_uri() + "?mode=ro", uri=True) as db:
        require(db.execute("PRAGMA integrity_check").fetchone() == ("ok",) and
                db.execute("SELECT count(*) FROM unfinished").fetchone() == (0,) and
                db.execute("SELECT path,millis,paused,mode FROM bookmarks").fetchall() ==
                [(str(second), 6250, 1, 1)] and "临时 " not in "".join(db.iterdump()),
                "database integrity, directory bookmark and no temporary entries")


def check_exit(app, work, first):
    for phase in ("mac-cancel", "mac-wait", "mac-interrupt"):
        folder = work / phase
        source = folder / "素材 库/01 中文/同名.mp4"
        source.parent.mkdir(parents=True)
        os.link(first, source)
        if phase == "mac-interrupt":
            launch(app, folder, phase, "PASS unresolved directory request")
            launch(app, folder, "mac-recover", "PASS discard interrupted request")
        else:
            launch(app, folder, phase, "PASS exit task 2")
        files = list((folder / "Clips").rglob("*.mp4"))
        require(len(files) == (2 if phase == "mac-wait" else 0) and not list(folder.rglob("*.part")),
                phase + " published only completed jobs")
        with sqlite3.connect((folder / "library.sqlite3").as_uri()+"?mode=ro", uri=True) as db:
            require(db.execute("SELECT count(*) FROM unfinished").fetchone()==(0,), phase + " journal")


def check_preferences(app, work):
    prefs = work / "preferences"
    (prefs / "Clips").mkdir(parents=True)
    (prefs / "保存 目标").mkdir()
    launch(app, prefs, "mac-pref-write", "PASS accept new default directory")
    launch(app, prefs, "mac-pref-read", "PASS set zero volume before quit")
    launch(app, prefs, "mac-pref-zero", "PASS zero volume and default destination restored")
    require(digest(prefs / "保存 目标/暮光航线.mp4") == digest(app / "Contents/Resources/暮光航线.mp4"),
            "restored folder contains original demo bytes")
    invalid = work / "invalid"
    invalid.mkdir()
    (invalid / "preferences.ini").write_text("[General]\nvolume=200\nmuted=bad\nspeed=-1\ncheckUpdates=bad\n")
    launch(app, invalid, "mac-pref-corrupt", "PASS invalid preview values ignored")


def check_updates(app, work, online):
    folder = work / "updates"
    folder.mkdir()
    # Avoid a network request even when exercising the automatic toggle.
    settings = folder / "preferences.ini"
    settings.write_text(f"[General]\nlastUpdateCheck={int(time.time())}\nvolume=37\n")
    for phase, value in (("write", "true"), ("read", "false")):
        launch(app, folder, "mac-updates-" + phase, "PASS toggle and dismiss update settings")
        contents = settings.read_text()
        require(f"checkUpdates={value}" in contents and "volume=37" in contents, "isolated update preference")
    if online:
        launch(app, folder, "mac-updates-online", "PASS manual HTTPS check with automatic checks off")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", type=Path, default=ROOT / "build-macos/FrameDeck.app")
    parser.add_argument("--output", type=Path, default=ROOT / "out/workflow")
    parser.add_argument("--online", action="store_true", help="also check the GitHub release endpoint over HTTPS")
    parser.add_argument("--preview-4k", type=Path,
                        help="optional 12 s synthetic HEVC MP4 from test-macos.py")
    args = parser.parse_args()
    app = args.app.resolve()
    binary = app / "Contents/MacOS/FrameDeck"
    if "QtTest.framework" not in sp.check_output(["otool", "-L", binary], text=True):
        raise SystemExit("Run scripts/build-macos.py --smoke before testing.")
    ffmpeg = binary.parent / "Tools/ffmpeg"
    args.output.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(dir=args.output.resolve(), prefix="edit-"))
    print(work, flush=True)
    check_updates(app, work, args.online)
    check_preferences(app, work)
    library = work / "素材 库"
    first = library / "01 中文/同名.mp4"
    second = library / "02 第二组/同名.mp4"
    fixture(ffmpeg, first, 440)
    fixture(ffmpeg, second, 880)
    output = work / "保存 目标"
    output.mkdir()
    for relative in ["临时 A/同名.mp4", "临时 B/同名.mp4", ".ignore.mp4",
                     "素材 库/.隐藏.mp4", "素材 库/__MACOSX/索引.mp4"]:
        path = work / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        os.link(first, path)
    (library / "空.mp4").touch()
    hidden = library / "Finder 隐藏.mp4"
    hidden.write_bytes(b"excluded by UF_HIDDEN")
    sp.run(["/usr/bin/chflags", "hidden", hidden], check=True)
    sources = {path: digest(path) for path in work.rglob("*.mp4")}
    launch(app, work, "mac-workflow", "PASS quit with temporary list active")
    launch(app, work, "mac-resume", "PASS refresh keeps current position")
    require("volume=83" not in (work / "preferences.ini").read_text(),
            "temporary instance cannot overwrite saved preferences")
    require(all(digest(path) == saved for path, saved in sources.items()), "unchanged inputs")
    check_results(ffmpeg, work, second, output)
    launch(app, work, "mac-finder", "PASS Launch Services opened the video", work / "临时 B/同名.mp4")
    # Change only this fixture's two saved settings to model a disconnected drive.
    with sqlite3.connect(work / "library.sqlite3") as db:
        db.execute("UPDATE settings SET root=?, output=? WHERE id=1",
                   (str(work / "unmounted-source"), str(work / "unmounted-destination")))
    launch(app, work, "mac-missing", "PASS select available directory again")
    check_exit(app, work, first)
    demo = work / "demo"
    demo.mkdir()
    silent = demo / "无声.mp4"
    base = [ffmpeg, "-nostdin", "-v", "error", "-n"]
    sp.run([*base, "-i", first, "-an", "-vf",
            "select='if(between(n,48,112),not(mod(n,2)),1)'", "-fps_mode", "vfr",
            "-c:v", "libx264", "-threads:v", "3", "-preset", "veryfast", silent],
           timeout=30, check=True)
    launch(app, demo, "mac-demo", "PASS switch resets timeline and peaks")
    launch(app, demo, "mac-silent", "PASS exclusive end of file", "--args", silent)
    sp.run([*base, "-f", "lavfi", "-i", "anullsrc=r=12000:cl=mono:d=3599[a];"
            "sine=sample_rate=12000:duration=1[b];[a][b]concat=n=2:v=0:a=1",
            "-c:a", "flac", demo / "一小时.flac"], timeout=45, check=True)
    sp.run([*base, "-i", first, "-itsoffset", "2", "-f", "lavfi", "-i",
            "sine=frequency=540:sample_rate=12000:duration=10", "-map", "0:v", "-map",
            "0:a", "-map", "1:a", "-c", "copy", "-c:a:1", "flac", demo / "双轨.mkv"],
           timeout=30, check=True)
    launch(app, demo, "mac-envelope", "PASS second stream with delay and no stale peaks")
    if args.preview_4k:
        uhd = work / "preview-4k"
        uhd.mkdir()
        launch(app, uhd, "mac-preview", "PASS stable preview", "--args", args.preview_4k.resolve())


if __name__ == "__main__":
    main()
