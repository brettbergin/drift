"""Publish exactly the Windows packages that passed both native jobs."""
import hashlib
import json
from pathlib import Path
import tempfile
from unittest import TestCase
from unittest.mock import patch

import release


class WindowsRelease(TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dist = Path(folder.name)
        self.repo = "owner/drift"
        self.tag = "v1.2.3"
        self.commit = "a" * 40
        self.prefix = "Drift-1.2.3-windows-x64"
        self.assets = []
        for suffix in [".zip", "-setup.exe"]:
            path = self.dist / (self.prefix + suffix)
            path.write_bytes(b"test package")
            checksum = self.dist / (path.name + ".sha256")
            checksum.write_text(f"{self.digest(path)}  {path.name}\n")
            self.assets.extend([path, checksum])
        (self.dist / (self.prefix + "-tests.zip")).write_bytes(b"private test kit")
        self.remote = {"draft": False, "assets": [{"name": "drift.json", "digest": "existing"}]}
        self.uploads = []

    @staticmethod
    def digest(path):
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def gh(self, *args):
        if args == ("api", f"repos/{self.repo}/commits/refs/tags/{self.tag}"):
            return json.dumps({"sha": self.commit})
        if args == ("api", f"repos/{self.repo}/releases/tags/{self.tag}"):
            return json.dumps(self.remote)
        self.assertEqual(args[:3], ("release", "upload", self.tag))
        self.assertEqual(args[-3:], ("--clobber", "--repo", self.repo))
        self.uploads.extend(Path(arg) for arg in args[3:-3])
        self.remote["assets"].extend(
            {"name": p.name, "digest": "sha256:" + self.digest(p)} for p in self.uploads
        )

    def publish(self, commit=None):
        with patch.object(release, "gh", self.gh):
            release.publish(self.repo, self.tag, commit or self.commit, self.dist)

    def test_only_the_two_packages_and_their_checksums_ship(self):
        self.publish()
        self.assertCountEqual(self.uploads, self.assets)

    def test_moved_tag_or_draft_stops_before_upload(self):
        with self.assertRaisesRegex(ValueError, "tag"):
            self.publish("b" * 40)
        self.remote["draft"] = True
        with self.assertRaisesRegex(ValueError, "draft"):
            self.publish()
        self.assertFalse(self.uploads)

    def test_mismatched_installer_or_zip_stops_the_entire_upload(self):
        for path in self.assets[::2]:
            with self.subTest(path=path.name):
                path.write_bytes(b"changed")
                with self.assertRaisesRegex(ValueError, "checksum"):
                    self.publish()
                path.write_bytes(b"test package")
        self.assertFalse(self.uploads)

    def test_invalid_tag_is_rejected_before_contacting_github(self):
        with patch.object(release, "gh") as gh:
            with self.assertRaisesRegex(ValueError, "tag"):
                release.publish(self.repo, "main", self.commit, self.dist)
            gh.assert_not_called()

    def test_missing_checksum_stops_the_entire_upload(self):
        self.assets[-1].unlink()
        with self.assertRaises(FileNotFoundError):
            self.publish()
        self.assertFalse(self.uploads)

    def test_verify_the_uploaded_files_too(self):
        with patch.object(self, "digest", return_value="0" * 64):
            with self.assertRaisesRegex(ValueError, "uploaded"):
                self.publish()
