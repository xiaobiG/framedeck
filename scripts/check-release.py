"""Inspect the exact release payload, including nested notice archives, without launching the UI."""
import argparse
import hashlib
import io
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time
import zipfile


def require(value, message):
    if not value:
        raise SystemExit(message)


def digest(data):
    return hashlib.sha256(data).hexdigest().upper()


def check_private(name, data):
    # The bundle contains upstream notices. Preserve upstream credits and licenses.
    lowered = data.lower()
    locations = {Path(__file__).resolve().parents[1], Path.home()}
    for base in locations:
        for text in {str(base), base.as_posix(), str(base).replace("\\", "\\\\")}:
            for codec in ("utf-8", "utf-16le"):
                if len(text) > 4 and text.lower().encode(codec) in lowered:
                    raise SystemExit(f"Local path embedded in {name}")
    if name.endswith(("FrameDeck.exe", "MpvQt.dll", "build.json")):
        for marker in ("\\users\\", "/users/", "/home/"):
            for codec in ("utf-8", "utf-16le"):
                require(marker.encode(codec) not in lowered, f"User path in {name}")
    if name.endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(data)) as nested:
            for file in nested.infolist():
                require(not file.filename.startswith("/") and ".." not in file.filename.split("/")
                        and ".git" not in file.filename.split("/"), "Invalid notice archive")
                check_private(file.filename, nested.read(file))


def verify(path):
    contents = Path(str(path) + ".sha256").read_text("ascii").strip()
    require(contents == digest(path.read_bytes()) + "  " + path.name, "Incorrect archive checksum")
    with zipfile.ZipFile(path) as z:
        names = z.namelist()
        require(len({p.casefold() for p in names}) == len(names), "Duplicate filename")
        for name in names:
            if name == "FrameDeck/Tools/FrameDeck-demo.mp4":
                continue
            require(name.startswith("FrameDeck/") and not re.search(
                r"(?i)(?:\\|:|//|/(?:\.\.?|\.git|data|clips|\.deps|target|build)/|Qt6Test|qmldbg_|"
                r"\.(?:sqlite3.*|ini|log|pdb|wsb|part|mp4|mov|mkv|webm|env|xlsx)$)", name
            ), "Unexpected package entry")
        manifest = "FrameDeck/files.sha256"
        entries = {}
        for line in z.read(manifest).decode("ascii").splitlines():
            sha, name = line.split("  ", 1)
            require(name not in entries and re.fullmatch("[0-9A-F]{64}", sha), "Invalid manifest")
            entries[name] = sha
        require({f"FrameDeck/{name}" for name in entries} | {manifest} ==
                {n for n in names if not n.endswith("/")}, "Manifest does not cover all files")
        for needed in ("FrameDeck.exe", "Tools/ffmpeg.exe", "Tools/ffprobe.exe", "Tools/FrameDeck-demo.mp4", "LICENSE",
                       "Licenses/NOTICE.txt", "Licenses/MpvQt-source.zip", "Licenses/Rust-notices.zip",
                       "Licenses/FFmpeg-LICENSE.txt", "Licenses/mpv-Copyright.txt",
                       "Licenses/Qt-components.json", "platforms/qwindows.dll", "libmpv-2.dll",
                       "MpvQt.dll", "Qt6Quick.dll", "msvcp140.dll", "vcruntime140.dll"):
            require(needed in entries, "Missing " + needed)
        for name, sha in entries.items():
            data = z.read("FrameDeck/" + name)
            require(digest(data) == sha, "Manifest mismatch")
            check_private(name, data)
        with tempfile.TemporaryDirectory() as folder:
            for name in ("ffmpeg", "ffprobe"):
                z.extract("FrameDeck/Tools/" + name + ".exe", folder)
            tools = Path(folder) / "FrameDeck" / "Tools"
            movie = Path(folder) / "sample.mp4"
            env = {**os.environ, "PATH": str(Path(os.environ["SystemRoot"]) / "System32")}
            def run(tool, *args):
                return subprocess.check_output([tools / (tool + ".exe"), "-v", "error", *args],
                                               env=env, cwd=folder)
            demo = z.extract("FrameDeck/Tools/FrameDeck-demo.mp4", folder)
            require(run("ffprobe", "-select_streams", "v:0", "-show_entries", "stream=nb_frames",
                        "-of", "csv=p=0", demo).strip() == b"288", "Invalid built-in practice clip")
            run("ffmpeg", "-xerror", "-i", demo, "-map", "0:v", "-map", "0:a", "-f", "null", "-")
            run("ffmpeg", "-nostdin", "-f", "lavfi", "-i", "testsrc2=size=160x90:rate=24:duration=1",
                "-c:v", "libx264", movie)
            require(run("ffprobe", "-select_streams", "v:0", "-show_entries", "stream=nb_frames",
                        "-of", "csv=p=0", movie).strip() == b"24", "Unexpected frame count")
            run("ffmpeg", "-xerror", "-i", movie, "-f", "null", "-")
            # Windows may briefly retain an image mapping after process exit.
            for exe in tools.glob("*.exe"):
                for attempt in range(10):
                    try:
                        exe.unlink()
                        break
                    except PermissionError:
                        if attempt == 9:
                            raise
                        time.sleep(0.25)
    print(f"Verified {len(entries)} files, package privacy checks and bundled media tools")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("archive", type=Path, help="Trusted ZIP produced by scripts/portable.ps1")
    verify(parser.parse_args().archive.resolve())
