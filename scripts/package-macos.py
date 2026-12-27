"""Build or verify a relocatable local arm64 app, without installing it."""
import argparse
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess as sp

ROOT = Path(__file__).resolve().parents[1]
QT = ROOT / ".deps/macos/Qt"
PREFIX = ROOT / ".deps/macos/prefix/lib"
SOURCE = ROOT / "build-macos/FrameDeck.app/Contents"
TOOLS = ("FrameDeck", "FrameDeckWatch", "Tools/ffmpeg", "Tools/ffprobe")
SYSTEM = ("/usr/lib/", "/System/Library/")


def require(test, message):
    if not test:
        raise SystemExit(message)


def output(*args):
    return sp.check_output(args, text=True)


def commands(file):
    text = output("otool", "-arch", "arm64", "-l", file)
    for block in text.split("Load command ")[1:]:
        kind = re.search(r"\bcmd LC_(\w+)", block)[1]
        if kind == "BUILD_VERSION":
            yield "MINOS", re.search(r"\bminos ([\d.]+)", block)[1]
        elif kind == "RPATH" or "DYLIB" in kind:
            yield kind, re.search(r"\b(?:name|path) (.*) \(offset \d+\)", block)[1]


def resolve_library(name, source, rpaths):
    # Resolve against the original loader before stripping its LC_RPATH entries.
    # Keep the requested filename even if Homebrew symlinks it to a patch version.
    if name.startswith("@rpath/"):
        candidates = [root + "/" + name.removeprefix("@rpath/") for root in rpaths]
    else:
        candidates = [name]
    for candidate in candidates:
        if candidate.startswith("@loader_path/"):
            path = source.parent / candidate.removeprefix("@loader_path/")
        else:
            path = Path(candidate)
        if not path.is_absolute():
            continue
        resolved = path.resolve()
        if (resolved.is_relative_to(PREFIX) or resolved.is_relative_to("/opt/homebrew")) and resolved.is_file():
            return path
    raise SystemExit(f"Unknown dependency {name} in {source.name}")


def signed(file):
    sp.run(["codesign", "--force", "--sign", "-", "--timestamp=none", file], check=True)


def arm(source, dest):
    dest.parent.mkdir(exist_ok=True, parents=True)
    require(not dest.exists(), f"Duplicate image {dest.name}")
    archs = output("lipo", "-archs", source).split()
    require("arm64" in archs, f"Missing arm64 in {source.name}")
    if len(archs) > 1:
        sp.run(["lipo", source, "-thin", "arm64", "-output", dest], check=True)
    else:
        shutil.copy(source, dest)


def notices(resources, images):
    src = QT.parent / "src"
    directory = resources / "Licenses"
    directory.mkdir()
    for rel in ("mpv/Copyright", "mpv/LICENSE.GPL", "mpv/LICENSE.LGPL", "libplacebo/LICENSE",
                "libass/COPYING", "fribidi/COPYING"):
        shutil.copyfile(src / rel, directory / rel.replace("/", "-"))
    shutil.copytree(src / "mpvqt-local/LICENSES", directory / "MpvQt")
    for program in ("ffmpeg", "ffprobe"):
        tool = SOURCE / "MacOS/Tools" / program
        (directory / (program + ".txt")).write_text(output(tool, "-hide_banner", "-L") + "\n" +
            output(tool, "-version").splitlines()[0] + "\n")
    # Relative names only. This inventory must also be valid after moving.
    names = sorted(str(image.relative_to(resources.parent)) for image in images)
    (resources / "runtime.txt").write_text("\n".join(names) + "\n")


def qml(contents, add):
    # macdeployqt also deploys unrelated optional styles and SQL drivers,
    # some of which link to non-existent databases on the build host.
    scan = output(QT / "libexec/qmlimportscanner", "-rootPath", ROOT / "app",
                  "-importPath", QT / "qml")
    for module in json.loads(scan):
        name = module["name"]
        if name.startswith("QtQuick.Controls.") and name.split(".")[2] not in ("Basic", "impl"):
            continue
        if name in ("Deck", "QtQuick.NativeStyle"):
            continue
        require("relativePath" in module, f"Unresolved QML import {name}")
        rel = Path(module["relativePath"])
        src = QT / "qml" / rel
        dst = contents / "Resources/qml" / rel
        dst.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src / "qmldir", dst / "qmldir")
        for file in src.glob("*.qml"):
            shutil.copyfile(file, dst / file.name)
        if (src / "qml").is_dir():
            shutil.copytree(src / "qml", dst / "qml")
        if "plugin" in module:
            lib = "lib" + module["plugin"] + ".dylib"
            path = contents / "PlugIns/quick" / lib
            add(src / lib, path)
            (dst / lib).symlink_to(os.path.relpath(path, dst))
    for rel in ("platforms/libqcocoa.dylib", "imageformats/libqjpeg.dylib",
                "imageformats/libqsvg.dylib", "iconengines/libqsvgicon.dylib"):
        add(QT / "plugins" / rel, contents / "PlugIns" / rel)


def package(bundle, smoke):
    require(not bundle.exists() and not bundle.is_symlink(), "Destination already exists")
    cache = (ROOT / "build-macos/CMakeCache.txt").read_text().splitlines()
    require("CMAKE_BUILD_TYPE:STRING=Release" in cache, "Rebuild using the Release configuration")
    binary = SOURCE / "MacOS/FrameDeck"
    require(("QtTest.framework" in output("otool", "-L", binary)) == smoke,
            "Build the requested regular or --smoke app first")
    contents = bundle / "Contents"
    frameworks = contents / "Frameworks"
    frameworks.mkdir(parents=True)
    resources = contents / "Resources"
    resources.mkdir()
    shutil.copyfile(SOURCE / "Info.plist", contents / "Info.plist")
    for name in ("FrameDeck.icns", "暮光航线.mp4"):
        shutil.copyfile(SOURCE / "Resources" / name, resources / name)
    for notice in ("LICENSE", "docs/dependencies.md", "docs/macos.md", "docs/configuration.md"):
        shutil.copyfile(ROOT / notice, resources / Path(notice).name)
    (resources / "qt.conf").write_text("[Paths]\nPlugins = PlugIns\nQmlImports = Resources/qml\n")
    mapping = {}
    pending = []
    bundles = set()

    def add(source, target):
        if target in mapping:
            require(mapping[target] == source.resolve(), f"Conflicting library {target.name}")
            return
        mapping[target] = source.resolve(strict=True)
        pending.append((source, target))
        arm(source, target)

    def dependency(name, source, rpaths):
        if name.startswith("@rpath/Qt") and ".framework/" in name:
            relative = Path(name[len("@rpath/"):])
            require(".." not in relative.parts, f"Unexpected framework path {name}")
            target = frameworks / relative
            fw = frameworks / relative.parts[0]
            if fw not in bundles:
                bundles.add(fw)
                version = target.parent
                version.mkdir(parents=True)
                shutil.copytree((QT / "lib" / relative).parent / "Resources", version / "Resources",
                                ignore=shutil.ignore_patterns("*.prl", "*.dSYM"))
                (fw / "Versions/Current").symlink_to(version.name)
                (fw / "Resources").symlink_to("Versions/Current/Resources")
                (fw / target.name).symlink_to("Versions/Current/" + target.name)
            add(QT / "lib" / relative, target)
        else:
            src = resolve_library(name, source, rpaths)
            target = frameworks / src.name
            add(src, target)
        return target

    for tool in TOOLS:
        add(SOURCE / "MacOS" / tool, contents / "MacOS" / tool)
    qml(contents, add)
    while pending:
        source, target = pending.pop()
        flags = []
        loads = list(commands(target))
        rpaths = [name for kind, name in loads if kind == "RPATH"]
        for kind, name in loads:
            if kind == "RPATH":
                flags += ["-delete_rpath", name]
            elif kind == "ID_DYLIB":
                flags += ["-id", "@rpath/" + str(target.relative_to(frameworks))]
            elif kind != "MINOS" and not name.startswith(SYSTEM):
                dep = dependency(name, source, rpaths)
                flags += ["-change", name, "@loader_path/" + os.path.relpath(dep, target.parent)]
        if flags:
            sp.run(["install_name_tool", *flags, target], check=True)
    notices(resources, mapping)
    for target in mapping:
        if ".framework/" not in str(target.relative_to(contents)) and target.name != "FrameDeck":
            signed(target)
    for fw in sorted(bundles):
        signed(fw)
    signed(bundle)


def verify(bundle, smoke):
    contents = bundle / "Contents"
    info = plistlib.loads((contents / "Info.plist").read_bytes())
    require(info["CFBundleIdentifier"] == "io.github.xiaobig.FrameDeck" and
            info["CFBundleShortVersionString"] == info["CFBundleVersion"], "Unexpected app identity")
    minimum = tuple(map(int, info["LSMinimumSystemVersion"].split("."))) + (0,)
    files = set()
    for path in contents.rglob("*"):
        if path.is_symlink():
            require(path.resolve(strict=True).is_relative_to(contents), f"External link {path}")
        elif path.is_file():
            with path.open("rb") as f:
                if f.read(4) in (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf"):
                    files.add(path)
            require(not any(s in path.parts for s in ("Headers", "sqldrivers", "Data", "Clips"))
                    and path.suffix not in (".prl", ".sqlite3", ".dSYM"), f"Unwanted file {path.name}")
    runtime = (contents / "Resources/runtime.txt").read_text().splitlines()
    require(sorted(str(item.relative_to(contents)) for item in files) == runtime, "Runtime list mismatch")
    for file in sorted(files):
        require(output("lipo", "-archs", file).split() == ["arm64"], f"Not arm64-only {file}")
        for kind, name in commands(file):
            if kind == "MINOS":
                require(tuple(map(int, name.split("."))) <= minimum, f"Requires macOS {name}: {file}")
            elif kind == "ID_DYLIB":
                require(name.startswith("@rpath/"), f"Absolute identity {name}")
            elif kind != "RPATH" and name.startswith(SYSTEM):
                continue
            else:
                require(kind != "RPATH" and name.startswith("@loader_path/"),
                        f"Non-relocatable path in {file.name}: {name}")
                dest = (file.parent / name[len("@loader_path/"):]).resolve(strict=True)
                require(dest in files, f"Missing bundled image {name}")
    for tool in TOOLS:
        binary = contents / "MacOS" / tool
        require(binary in files and os.access(binary, os.X_OK), f"Missing executable {tool}")
    require((contents / "PlugIns/platforms/libqcocoa.dylib") in files, "Cocoa missing")
    for item in ("qt.conf", "FrameDeck.icns", "暮光航线.mp4", "LICENSE", "Licenses/ffmpeg.txt",
                 "qml/QtQuick/Controls/Basic/qmldir"):
        require((contents / "Resources" / item).stat().st_size > 0, f"Empty {item}")
    require(any(x.name == "QtTest" for x in files) == smoke, "Unexpected QtTest linkage")
    require((b"FRAMEDECK_SMOKE_DIR" in (contents / "MacOS/FrameDeck").read_bytes()) == smoke,
            "Unexpected test entry point")
    sp.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)
    print(f"PASS {len(files)} arm64 images and all links inside the bundle or macOS, signature valid")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path, help="new path ending in .app")
    parser.add_argument("--smoke", action="store_true", help="explicitly require the QtTest build")
    parser.add_argument("--verify", action="store_true", help="only check an existing bundle")
    parser.add_argument("--zip", action="store_true", help="also create a new, adjacent .zip")
    args = parser.parse_args()
    bundle = args.bundle.absolute()
    require(bundle.suffix == ".app", "Specify an .app destination")
    archive = bundle.with_suffix(".zip")
    if args.zip:
        require(not args.verify and not args.smoke, "Only archive a new regular build")
        require(not archive.exists() and not archive.is_symlink(), "ZIP already exists")
    if not args.verify:
        package(bundle, args.smoke)
    verify(bundle.resolve(strict=True), args.smoke)
    if args.zip:
        sp.run(["/usr/bin/ditto", "-c", "-k", "--norsrc", "--keepParent", bundle, archive], check=True)
        sp.run(["/usr/bin/unzip", "-tq", archive], check=True)


if __name__ == "__main__":
    main()
