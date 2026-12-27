"""Time full exports from test-macos.py fixtures and check the actual outputs."""
import argparse
import array
import hashlib
import json
import re
import statistics
import subprocess as sp
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def checksum(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def validate(tools, source, dest, uhd):
    raw = sp.check_output([tools / "ffprobe", "-v", "error", "-count_frames", "-show_streams",
                           "-of", "json", dest], timeout=60)
    video, audio = json.loads(raw)["streams"]
    expected = ("hevc", "yuv420p10le", 3840, 2160) if uhd else ("h264", "yuv420p", 1920, 1080)
    if (video["codec_name"], video["pix_fmt"], video["width"], video["height"]) != expected:
        raise ValueError("codec, pixel format or dimensions changed")
    if uhd and any(video[k] != "bt709" for k in ("color_primaries", "color_transfer", "color_space")):
        raise ValueError("unexpected 10-bit SDR color conversion")
    if int(video["nb_read_frames"]) != 96 or audio["codec_name"] != "aac":
        raise ValueError("frame count or audio track mismatch")
    if any(abs(float(s["duration"])-4) > .025 or abs(float(s["start_time"])) > .025
           for s in (video, audio)):
        raise ValueError("track start or duration mismatch")
    ff = tools / "ffmpeg"
    pcm = array.array("h", sp.check_output([ff, "-v", "error", "-xerror", "-i", dest, "-map",
        "0:a:0", "-ac", "1", "-ar", "48000", "-f", "s16le", "-"], timeout=30))
    middle = pcm[4800:-4800]
    hz = sum(a <= 0 < b for a, b in zip(middle, middle[1:])) * 48000 / len(middle)
    if abs(hz-523) > 3 or abs(len(pcm)-192000) > 1024:
        raise ValueError("audio frequency or length mismatch")
    # Normalize both PTS origins, then require one comparison per source frame.
    result = sp.run([ff, "-nostats", "-hide_banner", "-xerror", "-ss", "2", "-t", "4",
                     "-i", source, "-i", dest, "-an", "-lavfi",
                     "[0:v]setpts=PTS-STARTPTS[a];[1:v]setpts=PTS-STARTPTS[b];"
                     "[a][b]ssim=shortest=1:stats_file=-", "-f", "null", "-"],
                    check=True, capture_output=True, text=True, timeout=90)
    if len(re.findall(r"^n:", result.stdout, re.MULTILINE)) != 96:
        raise ValueError("SSIM comparison did not cover 96 frames")
    return float(re.search(r"All:([0-9.]+)", result.stderr)[1])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixtures", type=Path, help="unaltered synthetic run directory from test-macos.py")
    parser.add_argument("--app", type=Path, default=ROOT / "build-macos/FrameDeck.app")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--baseline-app", type=Path)
    parser.add_argument("--baseline-runner", type=Path, help="example compiled against the older core")
    args = parser.parse_args()
    if bool(args.baseline_app) != bool(args.baseline_runner) or args.rounds < 1:
        parser.error("use both baseline arguments together and at least one round")
    args.output.mkdir(exist_ok=True, parents=True)
    work = Path(tempfile.mkdtemp(dir=args.output.resolve(), prefix="compare-"))
    print(work, flush=True)
    tools = args.app.resolve() / "Contents/MacOS/Tools"
    runner = ROOT / "target/release/examples/compare"
    fixture = args.fixtures.resolve()
    hd = fixture / "测试 H264 1080p.mp4"
    hevc = fixture / "测试 HEVC 4K.mp4"
    original = [checksum(hd), checksum(hevc)]
    uhd = work / "SDR 10-bit.mp4"
    # Only for the known SDR testsrc2 fixture. Do not infer a transfer
    # function for untagged real footage.
    sp.run([tools / "ffmpeg", "-nostdin", "-v", "error", "-n", "-i", hevc, "-c", "copy",
            "-bsf:v", "hevc_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1",
            "-tag:v", "hvc1", uhd], check=True)
    modes = {"software": (runner, tools, "software"), "hardware": (runner, tools, "hardware")}
    if args.baseline_app:
        modes["previous"] = (args.baseline_runner.resolve(),
                             args.baseline_app.resolve() / "Contents/MacOS/Tools", "software")
    records = []
    for source, label in ((hd, "1080p"), (uhd, "4K")):
        digest = checksum(source)
        folder = work / label
        folder.mkdir()
        for n in range(args.rounds+1):
            order = list(modes)
            order = order[n % len(order):] + order[:n % len(order)]
            if n == args.rounds:
                order = ["smart"]
            for name in order:
                exe, media_tools, mode = modes.get(name, (runner, tools, "smart"))
                row = json.loads(sp.check_output([exe, media_tools, source, folder, "2", "6", mode],
                                                  timeout=240))
                actual = row["methods"][-1].splitlines()[0]
                if name == "hardware" and "_videotoolbox" not in actual:
                    raise RuntimeError(f"hardware was not used: {actual}")
                if mode == "software" and "libx26" not in actual:
                    raise RuntimeError(f"unexpected baseline encoder: {actual}")
                row.update(mode=name, clip=label, trial=n+1)
                records.append(row)
                print(label, name, round(row["seconds"], 3), actual, flush=True)
        if checksum(source) != digest:
            raise ValueError("input changed")
        for row in records:
            if row["clip"] == label:
                row["ssim"] = validate(tools, source, folder / row["file"], source == uhd)
        for mode in [*modes, "smart"]:
            runs = [r for r in records if r["clip"] == label and r["mode"] == mode]
            print(label, mode, {k: statistics.median(r[k] for r in runs)
                                for k in ("seconds", "ssim", "bytes")}, flush=True)
    if original != [checksum(hd), checksum(hevc)]:
        raise ValueError("fixture changed")
    with (work / "measurements.json").open("x", encoding="utf-8") as out:
        json.dump(records, out, indent=2, ensure_ascii=False)
    print("PASS timing, 96 frames, SSIM, AAC tone, timestamps, dimensions and source integrity")


if __name__ == "__main__":
    main()
