"""Produce and read back a new drag-to-install disk image."""
import argparse
import hashlib
import os
from pathlib import Path
import plistlib
import re
import subprocess as sp
import sys
import tempfile
import unicodedata

from mac_distribution import ROOT, prepare_dmg

POSITIONS = {"FrameDeck.app": (161, 184), "Applications": (499, 184)}


def manifest(bundle):
    def row(p):
        if p.is_symlink():
            return ("link", os.readlink(p))
        return (p.stat().st_mode & 0o111, hashlib.sha256(p.read_bytes()).digest())
    return {unicodedata.normalize("NFC", str(p.relative_to(bundle))): row(p)
            for p in bundle.rglob("*") if p.is_symlink() or p.is_file()}


def check_bundle(app):
    sp.run([sys.executable, "-B", ROOT / "scripts/package-macos.py", app, "--verify"], check=True)


def verify(image, app):
    from ds_store import DSStore
    sp.run(["hdiutil", "verify", "-quiet", image], check=True)
    info = plistlib.loads(sp.check_output(["diskutil", "image", "attach", "--readOnly",
                                          "--nobrowse", "--plist", image]))
    devices = info["system-entities"]
    device = devices[0]["dev-entry"]
    try:
        volume, = [Path(d["mount-point"]) for d in devices if d.get("mount-point")]
        target = volume / "FrameDeck.app"
        if os.readlink(volume / "Applications") != "/Applications" or target.is_symlink():
            raise SystemExit("Unexpected disk image links")
        if {p.name for p in volume.iterdir() if not p.name.startswith(".")} != set(POSITIONS):
            raise SystemExit("Unexpected visible items on disk image")
        if not (volume / ".background.tiff").is_file() or not (volume / ".VolumeIcon.icns").is_file():
            raise SystemExit("Missing Finder artwork")
        with DSStore.open(str(volume / ".DS_Store"), "r") as store:
            for name, xy in POSITIONS.items():
                if tuple(store[name]["Iloc"]) != xy:
                    raise SystemExit(f"Unexpected icon position for {name}")
        check_bundle(target)
        if manifest(target) != manifest(app):
            raise SystemExit("DMG contents differ from the original app")
        print("PASS mounted DMG, app signature and content, Applications link, artwork and icon locations")
    finally:
        sp.run(["diskutil", "eject", device], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("--output", type=Path, required=True, help="directory to place the new DMG")
    parser.add_argument("--verify", action="store_true", help="only verify a previously created image")
    args = parser.parse_args()
    app = args.app.resolve(strict=True)
    if app.name != "FrameDeck.app":
        parser.error("Expected FrameDeck.app")
    check_bundle(app)
    version = plistlib.loads((app / "Contents/Info.plist").read_bytes())["CFBundleVersion"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        parser.error("Expected a three-part version")
    dest = args.output.resolve()
    image = dest / f"FrameDeck-{version}-macOS-arm64.dmg"
    sha = image.with_suffix(".dmg.sha256")
    if not args.verify and any(p.exists() or p.is_symlink() for p in (image, sha)):
        parser.error("A DMG or checksum already exists. Use a fresh output directory.")
    if args.verify:
        if any(p.is_symlink() or not p.is_file() for p in (image, sha)):
            parser.error("Missing or linked DMG or checksum")
        digest = hashlib.sha256(image.read_bytes()).hexdigest()
        if sha.read_bytes() != f"{digest}  {image.name}\n".encode("ascii"):
            raise SystemExit("DMG checksum mismatch")
    prepare_dmg(offline=args.verify)
    if not args.verify:
        import dmgbuild
        dest.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=dest) as temp:
            sp.run([ROOT / "build-macos/FrameDeckArt", "--dmg", temp, version],
                   env=dict(os.environ, QT_QPA_PLATFORM="offscreen"), check=True)
            dmgbuild.build_dmg(str(image), "FrameDeck " + version, settings={
                "files": [str(app)], "symlinks": {"Applications": "/Applications"},
                "icon": str(app / "Contents/Resources/FrameDeck.icns"),
                "background": str(Path(temp) / "install.png"), "icon_locations": POSITIONS,
                "icon_size": 104, "text_size": 14, "window_rect": ((160, 120), (660, 420)),
                # SetFile on the signed app adds FinderInfo and breaks strict verification.
                "format": "ULFO",
            })
    verify(image, app)
    digest = hashlib.sha256(image.read_bytes()).hexdigest()
    line = f"{digest}  {image.name}\n"
    if args.verify:
        if sha.read_text(encoding="ascii") != line:
            raise SystemExit("DMG checksum mismatch")
    else:
        with sha.open("x", encoding="ascii") as stream:
            stream.write(line)
    print(line.strip())


if __name__ == "__main__":
    main()
