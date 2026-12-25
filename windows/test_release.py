"""Publish exactly the Windows packages that passed both native jobs."""
import hashlib
from pathlib import Path
import tempfile
from unittest import TestCase

import release


class WindowsRelease(TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dist = Path(folder.name)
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

    @staticmethod
    def digest(path):
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def packages(self, current=None):
        return release.packages(self.tag, self.commit, current or self.commit, self.remote, self.dist)

    def test_only_the_two_packages_and_their_checksums_ship(self):
        expected = self.packages()
        self.assertEqual(expected, {path: self.digest(path) for path in self.assets})
        self.remote["assets"].extend(
            {"name": path.name, "digest": "sha256:" + self.digest(path)} for path in self.assets
        )
        release.verify(expected, self.remote["assets"])

    def test_moved_tag_or_draft_stops_before_upload(self):
        with self.assertRaisesRegex(ValueError, "tag"):
            self.packages("b" * 40)
        self.remote["draft"] = True
        with self.assertRaisesRegex(ValueError, "draft"):
            self.packages()

    def test_mismatched_installer_or_zip_stops_the_entire_upload(self):
        for path in self.assets[::2]:
            with self.subTest(path=path.name):
                path.write_bytes(b"changed")
                with self.assertRaisesRegex(ValueError, "checksum"):
                    self.packages()
                path.write_bytes(b"test package")

    def test_invalid_tag_is_rejected_before_listing_packages(self):
        self.tag = "main"
        with self.assertRaisesRegex(ValueError, "tag"):
            self.packages()

    def test_missing_checksum_stops_the_entire_upload(self):
        self.assets[-1].unlink()
        with self.assertRaises(FileNotFoundError):
            self.packages()

    def test_verify_the_uploaded_files_too(self):
        expected = self.packages()
        assets = [{"name": p.name, "digest": "sha256:" + self.digest(p)} for p in self.assets]
        with self.assertRaisesRegex(ValueError, "uploaded"):
            release.verify(expected, assets[:-1])
        assets[-1]["digest"] = "sha256:" + "0" * 64
        with self.assertRaisesRegex(ValueError, "uploaded"):
            release.verify(expected, assets)
