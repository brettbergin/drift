"""The installer uses the exact ZIP and leaves files it did not ship alone."""
import tempfile
from pathlib import Path
from unittest import TestCase
from zipfile import ZipFile

import package


class Installer(TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.stage = Path(folder.name)
        self.archive = self.stage / "portable.zip"

    def test_no_wildcard_or_recursive_deletion(self):
        with ZipFile(self.archive, "w") as stream:
            stream.writestr("Drift/drift.exe", b"app")
            stream.writestr("Drift/packs/js/language.toml", b"pack")
        self.assertTrue(hasattr(package, "stage_installer"), "missing installer staging")
        package.stage_installer(self.archive, self.stage)
        self.assertEqual((self.stage / "Drift/drift.exe").read_bytes(), b"app")
        deletes = (self.stage / "remove.nsh").read_text().splitlines()
        self.assertEqual(set(deletes[:2]), {
            r'Delete "$INSTDIR\drift.exe"',
            r'Delete "$INSTDIR\packs\js\language.toml"',
        })
        self.assertEqual(deletes[2:], [r'RMDir "$INSTDIR\packs\js"', r'RMDir "$INSTDIR\packs"'])

    def test_archive_paths_cannot_escape_or_change_the_installer_script(self):
        self.assertTrue(hasattr(package, "stage_installer"), "missing installer staging")
        for name in ["top.txt", "Drift/../other", 'Drift/evil"', "Drift/$$", "Drift/*.rs",
                     "Drift/C:bad", r"Drift/..\other", "Drift/other\nDelete *"]:
            with self.subTest(name=name):
                with ZipFile(self.archive, "w") as stream:
                    stream.writestr(name, b"test")
                with self.assertRaises(ValueError):
                    package.stage_installer(self.archive, self.stage)
