"""Validate the optional updater in an isolated host using the packaged framework."""
import argparse
import os
from pathlib import Path
import plistlib
import re
import subprocess as sp
import sys
import tempfile
import uuid

from mac_distribution import ROOT, SDK, SPARKLE, prepare_sparkle


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path, help="trusted local Sparkle build of FrameDeck.app")
    args = parser.parse_args()
    app = args.app.resolve(strict=True)
    sp.run([sys.executable, "-B", ROOT / "scripts/package-macos.py", app, "--verify"], check=True)
    contents = app / "Contents"
    source = plistlib.loads((contents / "Info.plist").read_bytes())
    if not source.get("SUPublicEDKey"):
        parser.error("Build a separate test package with --sparkle-public-key first")
    version = source["CFBundleVersion"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        parser.error("Expected a three-part version")
    prepare_sparkle()
    qt = SDK / "Qt/lib"
    with tempfile.TemporaryDirectory() as temp:
        directory = Path(temp)
        bundle = directory / "StartCheck.app"
        binary = bundle / "Contents/MacOS/StartCheck"
        framework = bundle / "Contents/Frameworks/Sparkle.framework"
        binary.parent.mkdir(parents=True)
        framework.parent.mkdir()
        sp.run(["/usr/bin/ditto", contents / "Frameworks/Sparkle.framework", framework], check=True)
        info = {k: v for k, v in source.items() if k.startswith("SU") or k in (
            "CFBundleVersion", "CFBundleShortVersionString", "CFBundlePackageType", "LSMinimumSystemVersion")}
        info.update(CFBundleIdentifier="org.framedeck.test." + uuid.uuid4().hex,
                    CFBundleName="StartCheck", CFBundleExecutable="StartCheck", LSUIElement=True)
        (bundle / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
        moc = directory / "moc_updates.cpp"
        sp.run([SDK / "Qt/libexec/moc", ROOT / "app/updates.h", "-o", moc], check=True)
        flags = []
        for module in ("QtCore", "QtGui", "QtNetwork"):
            flags.extend([f"-I{qt}/{module}.framework/Headers", "-framework", module])
        sp.run(["xcrun", "clang++", "-include", "arm_acle.h", "-arch", "arm64", "-std=c++20", "-fobjc-arc",
                "-DFRAMEDECK_SPARKLE", f'-DFRAMEDECK_VERSION="{version}"', f"-F{qt}", f"-F{SPARKLE}",
                *flags, "-framework", "AppKit", "-framework", "Foundation", "-framework", "Sparkle",
                "-Wl,-rpath,@executable_path/../Frameworks", f"-Wl,-rpath,{qt}", "-o", binary,
                ROOT / "tests/updates.mm", ROOT / "app/updates.mm", moc], check=True)
        sp.run(["codesign", "-f", "-s", "-", "--timestamp=none", bundle], check=True)
        sp.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)
        env = {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "DYLD_PRINT_LIBRARIES": "1"}
        result = sp.run([binary, directory / "isolated.ini"], env=env, text=True, capture_output=True, timeout=15)
        loaded = str(framework.resolve() / "Versions/B/Sparkle") in result.stderr
        if result.returncode or not loaded:
            raise SystemExit("Updater startup failed or the packaged framework was not loaded")
        print(result.stdout.strip())


if __name__ == "__main__":
    main()
