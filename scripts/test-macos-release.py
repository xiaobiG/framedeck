"""Offline guard tests. No network, keychain, disk image mounts or publisher."""
import base64
import contextlib
import io
from pathlib import Path
import plistlib
import re
import runpy
import sys
import tempfile
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

from mac_distribution import ACCOUNT, RELEASES, ROOT, UPDATE_SETTINGS, public_key

release = runpy.run_path(str(ROOT / "scripts/release-macos.py"))
dmg = runpy.run_path(str(ROOT / "scripts/dmg-macos.py"))
VERSION = re.search(r"project\(FrameDeck VERSION ([0-9.]+) ", (ROOT / "CMakeLists.txt").read_text())[1]


class ReleaseChecks(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.directory = Path(tmp.name)
        self.image = self.directory / f"FrameDeck-{VERSION}-macOS-arm64.dmg"
        self.app = self.directory / "FrameDeck.app"
        (self.app / "Contents").mkdir(parents=True)
        self.info = dict(CFBundleIdentifier=ACCOUNT, CFBundleVersion=VERSION, LSMinimumSystemVersion="27.2")
        (self.app / "Contents/Info.plist").write_bytes(plistlib.dumps(self.info))
        self.target = self.directory / "review"
        self.args = ["test", str(self.app), "--artifacts", str(self.directory), "--output", str(self.target)]

    def test_note_and_feed_structure(self):
        self.assertIn(VERSION, release["notes"](self.info, "0" * 64))
        self.image.write_bytes(b"test")
        # Exercise serialization in memory only. No signed artifacts are created.
        data = base64.b64encode(bytes(range(64))).decode()
        channel = ET.fromstring(release["appcast"](self.info, self.image, data)).find("channel")
        prefix = "{" + release["NS"] + "}"
        self.assertEqual(channel.findtext(prefix + "bundleIdentifier"), ACCOUNT)
        item = channel.find("item")
        self.assertEqual(item.findtext(prefix + "version"), VERSION)
        self.assertEqual(item.findtext(prefix + "shortVersionString"), VERSION)
        self.assertEqual(item.findtext(prefix + "minimumSystemVersion"), "27.2")
        self.assertEqual(item.find("enclosure").attrib, {
            "url": f"{RELEASES}/download/macos-v{VERSION}/{self.image.name}",
            "type": "application/octet-stream", "length": "4", prefix + "edSignature": data,
        })

    def test_version_and_identity(self):
        for changes in [dict(CFBundleVersion="00.1.2"), dict(CFBundleVersion="999999.0.0"),
                        dict(CFBundleIdentifier="different")]:
            with self.assertRaises(SystemExit):
                release["release_version"]({**self.info, **changes})

    def test_sparkle_startup_policy(self):
        # Sparkle refuses to start with a required signed feed unless the
        # download is also verified before extraction.
        for option in ("SURequireFeedBundleIdentifier", "SURequireSignedFeed", "SUVerifyUpdateBeforeExtraction"):
            self.assertIs(UPDATE_SETTINGS[option], True)
        for option in ("SUAllowsKeyRotationBeforeExtraction", "SUAllowsPackageUpdates",
                       "SUEnableAutomaticChecks", "SUAutomaticallyUpdate", "SUSendProfileInfo"):
            self.assertIs(UPDATE_SETTINGS[option], False)

    def test_public_key(self):
        for invalid in ["", "n/a", base64.b64encode(bytes(32)).decode(), base64.b64encode(bytes(64)).decode()]:
            with self.assertRaises(SystemExit):
                public_key(invalid)

    def test_unsigned_or_existing(self):
        with patch("subprocess.run") as child, contextlib.redirect_stderr(io.StringIO()):
            for flags in [["--draft"], ["--sign"], ["--sign", "--draft"]]:
                with patch.object(sys, "argv", self.args + flags), self.assertRaises(SystemExit):
                    release["main"]()
                self.assertFalse(self.target.exists())
            self.target.mkdir()
            with patch.object(sys, "argv", self.args), self.assertRaisesRegex(SystemExit, "already exists"):
                release["main"]()
            child.assert_not_called()

    def test_checksum_before_mount(self):
        args = ["test", str(self.app), "--output", str(self.directory)]
        self.image.write_bytes(b"test")
        with patch("subprocess.run") as child, contextlib.redirect_stderr(io.StringIO()):
            with patch.object(sys, "argv", args), self.assertRaises(SystemExit):
                dmg["main"]()
            with patch.object(sys, "argv", args + ["--verify"]), self.assertRaises(SystemExit):
                dmg["main"]()
            self.image.with_suffix(".dmg.sha256").write_text("bad digest")
            with patch.object(sys, "argv", args + ["--verify"]), self.assertRaisesRegex(SystemExit, "checksum"):
                dmg["main"]()
            self.assertEqual(self.image.read_bytes(), b"test")
            # Only check_bundle may invoke an external process in these cases.
            self.assertTrue(all("package-macos.py" in str(call.args[0]) for call in child.call_args_list))


if __name__ == "__main__":
    unittest.main()
