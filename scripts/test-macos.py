"""Check local decoding and, unless --decode-only is set, the real Qt window."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parents[1]


def fixture(ffmpeg, output, size, hevc):
    # The two differently coloured marks make vertical flips and black frames
    # detectable in the rendered Qt window, independently of mpv screenshots.
    source = (f"testsrc2=size={size}:rate=24:duration=12,"
              "drawbox=x=iw*0.06:y=ih*0.09:w=iw*0.12:h=ih*0.12:color=red:t=fill,"
              "drawbox=x=iw*0.82:y=ih*0.79:w=iw*0.12:h=ih*0.12:color=blue:t=fill")
    video = (["-c:v", "libx265", "-pix_fmt", "yuv420p10le", "-tag:v", "hvc1",
              "-x265-params", "pools=4:log-level=error"]
             if hevc else ["-c:v", "libx264", "-threads:v", "4"])
    subprocess.run([ffmpeg, "-hide_banner", "-nostdin", "-v", "error", "-n",
                    "-f", "lavfi", "-i", source, "-f", "lavfi", "-i",
                    "sine=frequency=523:sample_rate=48000:duration=12,volume=0.10",
                    *video, "-preset", "ultrafast", "-g", "48", "-c:a", "aac",
                    "-b:a", "128k", str(output)], check=True)


def frame_hashes(ffmpeg, video, *, source=False):
    # Compare the decoded picture of each frame. The MP4 and Matroska time
    # bases can differ, so a hash of the container is not a useful reference.
    trim = ["-vf", "trim=start_frame=78:end_frame=102"] if source else []
    table = subprocess.check_output([
        ffmpeg, "-v", "error", "-xerror", "-nostdin", "-i", video, "-map", "0:v:0",
        *trim, "-fps_mode", "passthrough", "-threads:v", "2",
        "-f", "framehash", "-hash", "sha256", "-"], text=True, timeout=60)
    return [line.rsplit(",", 1)[-1].strip() for line in table.splitlines()
            if line and not line.startswith("#")]


def check_fragment(binary, source, folder, width, height, pixel_format):
    folder.mkdir()
    output = folder / "decoded.mkv"
    tools = binary.parent / "Tools"
    src_digest = hashlib.sha256(source.read_bytes()).digest()
    command = [binary, "--decode-fragment", source, folder, "3250000", "4250000"]
    subprocess.run(command, check=True, timeout=60)
    stream, = json.loads(subprocess.check_output([
        tools / "ffprobe", "-v", "error", "-count_frames", "-show_entries",
        "stream=width,height,codec_name,nb_read_frames,pix_fmt", "-of", "json",
        output], timeout=60))["streams"]
    if (stream["codec_name"], stream["width"], stream["height"], stream["nb_read_frames"],
            stream["pix_fmt"]) != ("ffv1", width, height, "24", pixel_format):
        raise SystemExit(f"Unexpected recovery stream: {stream}")
    expected = frame_hashes(tools / "ffmpeg", source, source=True)
    actual = frame_hashes(tools / "ffmpeg", output)
    if len(set(expected)) != 24 or len(expected) != 24 or actual != expected:
        raise SystemExit(f"Expected exactly source frames 78 through 101: {source.name}")
    # A second request must reject the occupied working directory.
    out_digest = hashlib.sha256(output.read_bytes()).digest()
    if (subprocess.run(command, timeout=60).returncode != 2
            or hashlib.sha256(output.read_bytes()).digest() != out_digest
            or hashlib.sha256(source.read_bytes()).digest() != src_digest):
        raise SystemExit(f"Source or recovery file protection failed: {source.name}")
    print(f"PASS {width}x{height} {pixel_format} FFV1 frames 78..101, no overwrite", flush=True)


def check_supervisor(binary, work):
    # Close the same pipe as cancellation or an unexpected parent exit. The
    # fixture is bounded even if a broken supervisor fails to stop the encoder.
    partial = work / "interrupted.mkv.part"
    args = [binary.with_name("FrameDeckWatch"), "ffmpeg", "-nostdin", "-v", "error", "-n", "-re",
            "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=24:duration=5",
            "-c:v", "ffv1", "-flush_packets", "1", "-f", "matroska", partial]
    with subprocess.Popen(args, stdin=subprocess.PIPE) as worker:
        start = time.monotonic()
        while not partial.exists() or partial.stat().st_size < 32000:
            if worker.poll() is not None or time.monotonic() - start > 3:
                raise SystemExit("Media worker failed to start writing")
            time.sleep(.02)
        child = subprocess.check_output(["pgrep", "-P", str(worker.pid)], text=True).strip()
        worker.stdin.close()
        if worker.wait(timeout=2) == 0:
            raise SystemExit("Interrupted worker reported success")
    size = partial.stat().st_size
    time.sleep(.25)
    if (not child.isdecimal() or partial.stat().st_size != size or
            subprocess.run(["ps", "-p", child, "-o", "pid="], capture_output=True).returncode != 1):
        raise SystemExit("Encoder survived the parent pipe closing")
    print("PASS interrupted worker reaped, partial file stopped growing", flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--app", type=Path, default=ROOT / "build-macos/FrameDeck.app")
    parser.add_argument("--output", type=Path, default=ROOT / "out/playback")
    parser.add_argument("--ffmpeg", default="ffmpeg")
    parser.add_argument("--decode-only", action="store_true",
                        help="verify the app's fragment decoder without opening a window")
    args = parser.parse_args()
    binary = args.app.resolve() / "Contents/MacOS/FrameDeck"
    if not args.decode_only and "QtTest.framework" not in subprocess.check_output(
            ["otool", "-L", binary], text=True):
        raise SystemExit("Run scripts/build-macos.py --smoke before testing.")
    args.output.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(dir=args.output.resolve(), prefix="run-"))
    print(work, flush=True)
    fullhd = work / "测试 H264 1080p.mp4"
    uhd = work / "测试 HEVC 4K.mp4"
    fixture(args.ffmpeg, fullhd, "1920x1080", False)
    fixture(args.ffmpeg, uhd, "3840x2160", True)
    check_fragment(binary, fullhd, work / ".framedeck-mpv-hd", 1920, 1080, "yuv420p")
    check_fragment(binary, uhd, work / ".framedeck-mpv-uhd", 3840, 2160, "yuv420p10le")
    check_supervisor(binary, work)
    if args.decode_only:
        return
    for mode, source in (("software", fullhd), ("auto", fullhd), ("uhd", uhd)):
        folder = work / mode
        folder.mkdir()
        env = dict(os.environ, QSG_INFO="1", FRAMEDECK_SMOKE_DIR=str(folder),
                   FRAMEDECK_DATA_DIR=str(folder), FRAMEDECK_LIBRARY_TEST="playback",
                   FRAMEDECK_PLAYBACK_MODE=mode)
        with (folder / "console.log").open("wb") as log:
            result = subprocess.run([str(binary), str(source)], env=env, timeout=150,
                                    stdout=log, stderr=subprocess.STDOUT)
        evidence = folder / "playback.log"
        if evidence.exists():
            report = evidence.read_text()
            print(report, flush=True)
            if result.returncode and "active=0" in report:
                raise SystemExit("Blocked: window lost focus. Keep FrameDeck in the foreground during the test.")
        result.check_returncode()
        if not evidence.exists() or not evidence.read_text().endswith("PASS playback\n"):
            raise SystemExit("No playback result. Build with FRAMEDECK_SMOKE=ON.")


if __name__ == "__main__":
    main()
