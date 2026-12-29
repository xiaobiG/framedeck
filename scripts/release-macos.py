"""Review a macOS release locally. Only --draft uploads assets, never a public release."""
import argparse
import base64
import hashlib
from pathlib import Path
import plistlib
import re
import subprocess as sp
import sys
import xml.etree.ElementTree as ET

from mac_distribution import ACCOUNT, RELEASES, REPOSITORY, ROOT, SPARKLE, prepare_sparkle, public_key

NS = "http://www.andymatuschak.org/xml-namespaces/sparkle"
ET.register_namespace("sparkle", NS)


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def output(*args):
    return sp.check_output(args, cwd=ROOT, text=True).strip()


def release_version(info):
    version = info["CFBundleVersion"]
    require(re.fullmatch(r"(?:0|[1-9][0-9]{0,5})(?:\.(?:0|[1-9][0-9]{0,5})){2}", version),
            "Invalid version number")
    cmake = (ROOT / "CMakeLists.txt").read_text()
    require(f"project(FrameDeck VERSION {version} " in cmake, "App version differs from CMake")
    require(info["CFBundleIdentifier"] == ACCOUNT, "Unexpected bundle identifier")
    return version


def notes(info, digest):
    version = release_version(info)
    changes = (ROOT / "CHANGELOG.md").read_text()
    section = re.search(rf"^## {re.escape(version)} [^\n]*\n(.*?)(?=^## |\Z)", changes, re.M | re.S)
    require(section and section[1].strip(), "Missing release notes")
    body = re.sub(r"\]\((?!https://)([^)#]+)\)", rf"](https://github.com/{REPOSITORY}/blob/macos-v{version}/\1)",
                  section[1].strip())
    return (f"## FrameDeck {version} · Apple Silicon\n\n"
            f"需要 macOS {info['LSMinimumSystemVersion']} 或更高版本。退出旧版，"
            "打开 DMG，将 FrameDeck 拖入「应用程序」。升级前请备份数据和成品。\n\n"
            f"{body}\n\nSHA-256 \x60{digest}\x60\n")


def appcast(info, image, signature):
    version = release_version(info)
    require(len(base64.b64decode(signature, validate=True)) == 64, "Invalid Ed25519 signature size")
    root = ET.Element("rss", version="2.0")
    channel = ET.SubElement(root, "channel")
    ET.SubElement(channel, "title").text = "FrameDeck for macOS"
    ET.SubElement(channel, "link").text = RELEASES
    ET.SubElement(channel, "description").text = "Apple Silicon"
    ET.SubElement(channel, f"{{{NS}}}bundleIdentifier").text = ACCOUNT
    item = ET.SubElement(channel, "item")
    ET.SubElement(item, "title").text = f"FrameDeck {version}"
    for name in ("version", "shortVersionString", "minimumSystemVersion"):
        value = info["LSMinimumSystemVersion"] if name == "minimumSystemVersion" else version
        ET.SubElement(item, f"{{{NS}}}{name}").text = value
    ET.SubElement(item, "enclosure", {
        "url": f"{RELEASES}/download/macos-v{version}/{image.name}",
        "length": str(image.stat().st_size),
        "type": "application/octet-stream",
        f"{{{NS}}}edSignature": signature,
    })
    ET.indent(root)
    return ET.tostring(root, encoding="utf-8", xml_declaration=True) + b"\n"


def sign_feed(info, image, feed):
    prepare_sparkle()
    # -p reads the public key for an existing account. Never generate or export a key.
    key = output(SPARKLE / "bin/generate_keys", "--account", ACCOUNT, "-p")
    require(public_key(key) == info["SUPublicEDKey"], "Signing account and app public key differ")
    signer = [SPARKLE / "bin/sign_update", "--account", ACCOUNT]
    signature = output(*signer, "-p", image)
    sp.run([*signer, "--verify", image, signature], check=True)
    with feed.open("xb") as fp:
        fp.write(appcast(info, image, signature))
    sp.run([*signer, feed], check=True)
    sp.run([*signer, "--verify", feed], check=True)


def draft_checks(app, image, tag, revision):
    for item in (app, image):
        signature = sp.run(["codesign", "-dv", "--verbose=4", item], check=True,
                           text=True, capture_output=True).stderr
        require("Authority=Developer ID Application: " in signature, "Developer ID signature required")
        sp.run(["codesign", "--verify", "--strict", item], check=True)
        sp.run(["xcrun", "stapler", "validate", item], check=True)
    sp.run(["spctl", "--assess", "--type", "execute", app], check=True)
    sp.run(["spctl", "--assess", "--type", "open", "--context", "context:primary-signature", image], check=True)
    ref = "refs/tags/" + tag
    remote = output("git", "ls-remote", f"https://github.com/{REPOSITORY}.git", ref, ref + "^{}")
    refs = {name: sha for sha, name in (row.split() for row in remote.splitlines())}
    require(refs.get(ref + "^{}", refs.get(ref)) == revision, "Remote Mac tag must point to this source revision")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path, help="packaged FrameDeck.app")
    parser.add_argument("--artifacts", required=True, type=Path, help="directory containing DMG and checksum")
    parser.add_argument("--output", required=True, type=Path, help="new local directory for notes and optional feed")
    parser.add_argument("--sign", action="store_true", help="sign local update assets with the existing Keychain key")
    parser.add_argument("--draft", action="store_true", help="also upload a new GitHub draft, requires --sign")
    args = parser.parse_args()
    if args.draft and not args.sign:
        parser.error("--draft requires --sign")
    app = args.app.resolve(strict=True)
    dest = args.output.absolute()
    require(not dest.exists() and not dest.is_symlink(), "Output already exists")
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    version = release_version(info)
    tag = "macos-v" + version
    image = args.artifacts.resolve() / f"FrameDeck-{version}-macOS-arm64.dmg"
    sha = image.with_suffix(".dmg.sha256")
    revision = info.get("FrameDeckSourceRevision")
    if args.sign:
        require(info.get("SUPublicEDKey"), "Only a Sparkle build can sign a release")
        require(revision and revision == output("git", "rev-parse", "HEAD") and
                not output("git", "status", "--porcelain"), "Rebuild from a clean checkout of this commit")
    sp.run([sys.executable, "-B", ROOT / "scripts/dmg-macos.py", app, "--output", image.parent, "--verify"],
           check=True)
    digest = hashlib.sha256(image.read_bytes()).hexdigest()
    expected = f"{digest}  {image.name}\n".encode("ascii")
    require(sha.read_bytes() == expected, "Image or checksum changed")
    if args.draft:
        draft_checks(app, image, tag, revision)
    body = notes(info, digest)
    dest.mkdir(parents=True)
    release_notes = dest / "notes.md"
    feed = dest / "appcast.xml"
    with release_notes.open("x", encoding="utf-8") as fp:
        fp.write(body)
    if args.sign:
        sign_feed(info, image, feed)
    if args.draft:
        require(hashlib.sha256(image.read_bytes()).hexdigest() == digest and sha.read_bytes() == expected,
                "Artifacts changed during signing")
        sp.run(["gh", "release", "create", tag, "--repo", REPOSITORY, "--draft", "--verify-tag",
                "--title", f"FrameDeck {version} for macOS", "--notes-file", release_notes,
                image, sha, feed], check=True)
    else:
        print("Local review only. No uploads.", tag, revision or "(uncommitted build)",
              "signed feed" if args.sign else "no feed")


if __name__ == "__main__":
    main()
