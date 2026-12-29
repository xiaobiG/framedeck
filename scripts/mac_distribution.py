"""Pinned, local-only build dependencies. No system Python installation."""
import base64
import binascii
from pathlib import Path
import subprocess as sp
import sys
import tarfile
import tempfile
import zipfile

from macos_sdk import download

ROOT = Path(__file__).resolve().parents[1]
SDK = ROOT / ".deps/macos"
CACHE = SDK / "archives"
SPARKLE = SDK / "Sparkle-2.11.1"
REPOSITORY = "xiaobiG/framedeck"
RELEASES = f"https://github.com/{REPOSITORY}/releases"
FEED = RELEASES + "/latest/download/appcast.xml"
ACCOUNT = "io.github.xiaobig.FrameDeck"
UPDATE_SETTINGS = dict(SUFeedURL=FEED, SUEnableAutomaticChecks=False, SUAutomaticallyUpdate=False,
                       SUScheduledCheckInterval=86400, SURequireSignedFeed=True, SUVerifyUpdateBeforeExtraction=True,
                       SURequireFeedBundleIdentifier=True, SUSendProfileInfo=False,
                       SUAllowsPackageUpdates=False, SUAllowsKeyRotationBeforeExtraction=False)
WHEELS = {
    "dmgbuild-2.0.0": ("c7/e6/c05f595fd48046d85e8dd47f6ef9d0f2ce82ad2c263f8e04c2fdf8fdcae3",
                       "3d4f33f3a0def7ae2a43701a40aa6ae341f90445433694abd4bc67aab779d2f8"),
    "ds_store-1.3.4": ("48/9d/ced6d5b2d74d6b30e8afbb384fe7425e521ce963053a72984865aa6a326c",
                       "6d8ae662921846c96b03c244a92aab19a5b4fb3d9cada118fc83cace9250f049"),
    "mac_alias-2.2.4": ("ef/5f/27dfff0e5ae012b4ddcf9db0357f64d51213b881dcef7d9acdedbf5ba42b",
                        "c20f95f75d7f966dd8ea2f84c317d4ff4abee0db9cc8a13b454891c15aa04226"),
}


def prepare_dmg(offline=False):
    if sys.version_info < (3, 11):
        raise SystemExit("Use Python 3.11+ to produce DMGs")
    CACHE.mkdir(parents=True, exist_ok=True)
    for name, (location, digest) in WHEELS.items():
        file = name + "-py3-none-any.whl"
        if offline and not (CACHE / file).is_file():
            raise SystemExit("Missing cached DMG dependencies. Build the image locally first.")
        archive = download(CACHE / file, f"https://files.pythonhosted.org/packages/{location}/{file}", digest)
        target = SDK / name
        if not target.exists():
            with tempfile.TemporaryDirectory(dir=SDK) as temp:
                with zipfile.ZipFile(archive) as wheel:
                    wheel.extractall(Path(temp) / name)
                (Path(temp) / name).rename(target)
        sys.path.insert(0, str(target))


def prepare_sparkle():
    CACHE.mkdir(parents=True, exist_ok=True)
    archive = download(CACHE / "Sparkle-2.11.1.tar.xz",
                       "https://github.com/sparkle-project/Sparkle/releases/download/2.11.1/Sparkle-2.11.1.tar.xz",
                       "d1ab0b72bb04127d1bc3c530a65521a69399149c772d18937e4b5a18a73ade98")
    if not SPARKLE.exists():
        with tempfile.TemporaryDirectory(dir=SDK) as temp:
            path = Path(temp) / SPARKLE.name
            path.mkdir()
            sp.run(["tar", "-xf", archive, "-C", path], check=True)
            path.rename(SPARKLE)
    sp.run(["codesign", "--verify", "--deep", "--strict", SPARKLE / "Sparkle.framework"], check=True)
    # Compare the two keychain clients to the pinned archive before running either.
    with tarfile.open(archive, "r:xz") as tar:
        for name in ("generate_keys", "sign_update"):
            tool = SPARKLE / "bin" / name
            with tar.extractfile("./bin/" + name) as trusted:
                if tool.is_symlink() or tool.read_bytes() != trusted.read():
                    raise SystemExit("Sparkle tool differs from its verified archive")


def public_key(value):
    try:
        raw = base64.b64decode(value, validate=True)
    except (binascii.Error, ValueError):
        raw = b""
    if len(raw) != 32 or not any(raw) or base64.b64encode(raw).decode() != value:
        raise SystemExit("Expected a Sparkle Ed25519 public key")
    return value
