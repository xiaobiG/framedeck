"""Build the local arm64 application using the SDK in .deps/macos."""
import argparse
import os
from pathlib import Path
import platform
import plistlib
import subprocess

from mac_distribution import SPARKLE, UPDATE_SETTINGS, prepare_sparkle, public_key


ROOT = Path(__file__).resolve().parents[1]
D = ROOT / ".deps/macos"
SRC = D / "src"
PREFIX = D / "prefix"


def environment():
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        raise SystemExit("This development build targets Apple Silicon.")
    qt = D / "Qt"
    os.environ.update({
        "PATH": os.pathsep.join(map(str, (PREFIX / "bin", qt / "bin", D / "venv/bin",
                                           "/opt/homebrew/bin", os.environ["PATH"]))),
        "CARGO_HOME": str(D / "cargo"),
        "QMAKE": str(qt / "bin/qmake"),
        "CMAKE_PREFIX_PATH": os.pathsep.join(map(str, (PREFIX, qt))),
        "PKG_CONFIG_PATH": str(PREFIX / "lib/pkgconfig"),
        # Qt 6.8's qyieldcpu.h needs the intrinsic declaration with recent Apple Clang.
        "CXXFLAGS_aarch64_apple_darwin": "-include arm_acle.h",
    })
    os.environ.setdefault("MACOSX_DEPLOYMENT_TARGET", ".".join(platform.mac_ver()[0].split(".")[:2]))


def cmake_flags():
    flags = ["-G", "Ninja", "-DCMAKE_BUILD_TYPE=Release", "-DCMAKE_OSX_ARCHITECTURES=arm64",
             f"-DCMAKE_OSX_DEPLOYMENT_TARGET={os.environ['MACOSX_DEPLOYMENT_TARGET']}",
             f"-DLibmpv_INCLUDE_DIRS={PREFIX}/include",
             f"-DLibmpv_LIBRARIES={PREFIX}/lib/libmpv.dylib"]
    sdk = Path(subprocess.check_output(["xcrun", "--show-sdk-path"], text=True).strip())
    if not (sdk / "System/Library/Frameworks/AGL.framework").exists():
        # Qt 6.8 adds an obsolete AGL link flag even when the SDK has no AGL stub.
        flags.append("-DWrapOpenGL_AGL:STRING=$<0:AGL>")
    return flags


def artwork(build, bundle):
    resources = bundle / "Contents/Resources"
    resources.mkdir(exist_ok=True)
    icon = resources / "FrameDeck.icns"
    demo = resources / "暮光航线.mp4"
    maker = build / "FrameDeckArt"
    if all(path.is_file() and path.stat().st_mtime > max(maker.stat().st_mtime, Path(__file__).stat().st_mtime)
           for path in (icon, demo)):
        return
    iconset = build / "FrameDeck.iconset"
    iconset.mkdir(exist_ok=True)
    ffmpeg = bundle / "Contents/MacOS/Tools/ffmpeg"
    # A quiet, deterministic surf sound. The silent lead-in and changing
    # amplitude also make the sample useful for checking timeline alignment.
    swells = [(1.5, .45, .60), (2.2, .18, .21), (3.5, .31, .83), (4.2, .4, .35),
              (5.7, .12, .32), (6.7, .56, .93), (7.8, .31, .47), (9.4, .26, .71),
              (10.2, .5, .4), (11.1, .24, .22)]
    gain = "+".join(f"{level}*exp(-pow((t-{time})/{width},2))" for time, width, level in swells)
    surf = ("anoisesrc=d=12:r=48000:c=pink:s=716:a=0.10,highpass=f=84,lowpass=f=4400,"
            f"aeval='val(0)*(0.01+{gain})',afade=t=in:st=0.45:d=0.6,afade=t=out:st=11:d=1")
    with subprocess.Popen([maker, iconset], stdout=subprocess.PIPE) as renderer:
        subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "rawvideo", "-pix_fmt", "bgra",
                        "-s", "1600x900", "-r", "24", "-i", "pipe:0",
                        "-f", "lavfi", "-i", surf, "-c:a", "aac", "-b:a", "112k", "-vf",
                        "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                        "-color_range", "tv", "-color_primaries", "bt709", "-color_trc", "bt709",
                        "-colorspace", "bt709", "-c:v", "libx264", "-threads:v", "4",
                        "-preset", "veryfast", "-crf", "17", "-g", "48", "-movflags", "+faststart",
                        "-y", build / "demo.mp4"], stdin=renderer.stdout, check=True)
        if renderer.wait() != 0:
            raise SystemExit("Could not generate app artwork")
    subprocess.run(["/usr/bin/iconutil", "-c", "icns", "-o", icon, iconset], check=True)
    (build / "demo.mp4").replace(demo)


def clean_revision():
    if not (ROOT / ".git").exists():
        return None
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()
    return None if git("status", "--porcelain") else git("rev-parse", "--verify", "HEAD")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--setup", action="store_true", help="prepare the local macOS SDK first")
    parser.add_argument("--smoke", action="store_true", help="include the interactive test driver")
    parser.add_argument("--sparkle-public-key", help="enable Sparkle with a base64 Ed25519 public key")
    args = parser.parse_args()
    environment()
    if args.setup:
        from macos_sdk import prepare
        prepare(D, cmake_flags())
    for component in (PREFIX / "bin/cargo", D / "Qt/bin/qmake", PREFIX / "lib/libmpv.dylib",
                      PREFIX / "lib/libMpvQt.dylib", SRC / "corrosion/CMakeLists.txt",
                      SRC / "cxx-qt-cmake/CMakeLists.txt"):
        if not component.exists():
            raise SystemExit(f"Missing {component.name}. Run scripts/build-macos.py --setup first.")
    build = ROOT / "build-macos"
    revision = clean_revision()
    key = public_key(args.sparkle_public_key) if args.sparkle_public_key is not None else None
    if key:
        prepare_sparkle()
    subprocess.run(["cmake", "-S", ROOT, "-B", build, *cmake_flags(),
                    f"-DFRAMEDECK_SPARKLE_SDK:PATH={SPARKLE if key else ''}",
                    "-DRust_CARGO_TARGET=aarch64-apple-darwin",
                    f"-DFETCHCONTENT_SOURCE_DIR_CXXQT={SRC}/cxx-qt-cmake",
                    f"-DFETCHCONTENT_SOURCE_DIR_CORROSION={SRC}/corrosion",
                    "-DFRAMEDECK_SMOKE=" + ("ON" if args.smoke else "OFF")], check=True)
    subprocess.run(["cmake", "--build", build, "-j", "5"], check=True)
    bundle = build / "FrameDeck.app"
    artwork(build, bundle)
    info = bundle / "Contents/Info.plist"
    metadata = plistlib.loads(info.read_bytes())
    metadata["CFBundleIconFile"] = "FrameDeck.icns"
    metadata.pop("FrameDeckSourceRevision", None)
    if revision and clean_revision() == revision:
        metadata["FrameDeckSourceRevision"] = revision
    # Toggling build variants reuses one build directory.
    for field in list(metadata):
        if field.startswith("SU"):
            del metadata[field]
    if key:
        metadata.update(SUPublicEDKey=key, **UPDATE_SETTINGS)
    metadata["NSHumanReadableCopyright"] = "© FrameDeck Contributors · GPL-3.0-or-later"
    metadata["CFBundleDocumentTypes"] = [{
        "CFBundleTypeName": "Video", "CFBundleTypeRole": "Viewer",
        "LSHandlerRank": "Alternate",
        "LSItemContentTypes": ["public.movie", "org.matroska.mkv", "org.webmproject.webm"],
    }]
    info.write_bytes(plistlib.dumps(metadata))
    # Local ad hoc signature only. Bind Info.plist and the copied media tools
    # after the final link, without accessing a developer identity or service.
    subprocess.run(["codesign", "--force", "--sign", "-", "--timestamp=none", bundle], check=True)
    subprocess.run(["codesign", "--verify", "--strict", "--deep", bundle], check=True)
    print(bundle)


if __name__ == "__main__":
    main()
