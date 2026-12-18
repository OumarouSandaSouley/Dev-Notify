import json
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import package_release


class PackageReleaseTests(unittest.TestCase):
    def test_packages_windows_and_unix_artifacts(self):
        for target, bundle, filename in [
            ("x86_64-pc-windows-msvc", "nsis", "DevNotify_0.1.0_x64-setup.exe"),
            ("x86_64-unknown-linux-gnu", "deb", "devnotify_0.1.0_amd64.deb"),
            ("aarch64-apple-darwin", "dmg", "DevNotify_0.1.0_aarch64.dmg"),
        ]:
            with self.subTest(target=target), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                release = root / "release"
                release.mkdir()
                exe = release / ("devnotify.exe" if "windows" in target else "devnotify")
                exe.write_bytes(b"binary")
                folder = release / "bundle" / bundle
                folder.mkdir(parents=True)
                (folder / filename).write_bytes(b"installer")
                output = root / "out"
                manifest = package_release.package(release, output, "0.1.0", target, bundle)
                self.assertEqual(manifest, json.loads((output / "manifest.json").read_text()))
                for artifact in manifest["artifacts"]:
                    self.assertEqual(artifact["sha256"], package_release.sha256(output / artifact["name"]))
                archive = output / manifest["artifacts"][0]["name"]
                if "windows" in target:
                    with zipfile.ZipFile(archive) as package:
                        self.assertIn("devnotify.exe", package.namelist())
                else:
                    with tarfile.open(archive) as package:
                        self.assertIn("devnotify", package.getnames())

    def test_missing_installer_fails(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "devnotify").write_bytes(b"binary")
            with self.assertRaises(ValueError):
                package_release.package(root, root / "out", "0.1.0", "x86_64-unknown-linux-gnu", "deb")


if __name__ == "__main__":
    unittest.main()
