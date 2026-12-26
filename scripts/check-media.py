"""Verify exports from scripts/smoke.ps1 with the 30 fps generated test inputs."""
from pathlib import Path
import json
import re
import subprocess
import sys


def ff(exe, *args):
    return subprocess.check_output([exe, "-v", "error", *map(str, args)])


def packets(video, at):
    data = ff("ffprobe", "-select_streams", "v:0", "-read_intervals",
              f"{max(at-1, 0)}%+12", "-show_packets", "-show_data_hash", "sha256",
              "-show_entries", "packet=pts_time,pos,data_hash", "-of", "json", video)
    return json.loads(data)["packets"]


def timestamp(h, m, s):
    return int(h) * 3600 + int(m) * 60 + int(s)


def verify(path):
    name, *parts = re.fullmatch(
        r"(S0-4K-(?:AVC|large|HEVC))_(\d+)-(\d+)-(\d+)\.000_(\d+)-(\d+)-(\d+)\.000(?:-\d+)?",
        path.stem).groups()
    a, b = timestamp(*parts[:3]), timestamp(*parts[3:])
    source = Path(__file__).resolve().parents[1] / ".deps" / (name + ".mp4")
    expected = [r for r in packets(source, a) if a <= float(r["pts_time"]) < b]
    actual = packets(path, 0)
    if not len(expected) == len(actual) == (b - a) * 30:
        raise ValueError(f"Unexpected frame count for {path}")
    for x, y in zip(expected, actual):
        if (x["data_hash"] != y["data_hash"] or
                abs(float(x["pts_time"]) - a - float(y["pts_time"])) > 0.000002):
            raise ValueError(f"Packet or timestamp mismatch in {path}")
    ff("ffmpeg", "-nostdin", "-xerror", "-i", path, "-f", "null", "-")
    print("OK", path.name, len(expected), expected[0]["pos"], flush=True)


if __name__ == "__main__":
    paths = sorted(Path(sys.argv[1]).glob("*.mp4"))
    if len(paths) != 10:
        raise SystemExit(f"Expected 10 MP4s, got {len(paths)}")
    for video in paths:
        verify(video)
