import io
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from package_npm import build
from package_release import sha256
from release_review import TARGETS


class NpmPackagingTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.source = self.root / "artifacts"
        self.output = self.root / "output"

    def artifact(self, target):
        directory = self.source / target
        directory.mkdir(parents=True)
        extension = TARGETS[target][0]
        archive = directory / f"devnotify-cli-2.0.0-{target}{extension}"
        if "windows" in target:
            with zipfile.ZipFile(archive, "w") as zip_file:
                zip_file.writestr("devnotify.exe", b"native")
        else:
            with tarfile.open(archive, "w:gz") as tar:
                info = tarfile.TarInfo("devnotify")
                info.size = 6
                tar.addfile(info, io.BytesIO(b"native"))
        (directory / "manifest.json").write_text(json.dumps({
            "version": "2.0.0", "target": target,
            "artifacts": [{"name": archive.name, "sha256": sha256(archive)}],
        }), encoding="utf-8")
        return archive

    def test_full_package_contains_executables_with_unix_modes(self):
        for target in TARGETS:
            self.artifact(target)
        tarball = build(self.source, self.output, "2.0.0", list(TARGETS))
        with tarfile.open(tarball) as tar:
            metadata = json.load(tar.extractfile("package/package.json"))
            self.assertEqual(metadata["version"], "2.0.0")
            self.assertNotIn("private", metadata)
            launcher = tar.extractfile("package/bin/devnotify.cjs").read()
            self.assertTrue(launcher.startswith(b"#!/usr/bin/env node\n"))
            for target in TARGETS:
                name = "devnotify.exe" if "windows" in target else "devnotify"
                member = tar.getmember(f"package/vendor/{target}/{name}")
                self.assertEqual(member.mode, 0o755)
                self.assertEqual(tar.extractfile(member).read(), b"native")

    def test_partial_package_is_private(self):
        target = "x86_64-pc-windows-msvc"
        self.artifact(target)
        tarball = build(self.source, self.output, "2.0.0", [target])
        with tarfile.open(tarball) as tar:
            self.assertTrue(json.load(tar.extractfile("package/package.json"))["private"])

    def test_missing_or_modified_artifacts_are_rejected(self):
        target = "x86_64-pc-windows-msvc"
        archive = self.artifact(target)
        with self.assertRaisesRegex(ValueError, "Missing targets"):
            build(self.source, self.output, "2.0.0", list(TARGETS))
        archive.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "mismatched artifact"):
            build(self.source, self.output, "2.0.0", [target])


if __name__ == "__main__":
    unittest.main()
