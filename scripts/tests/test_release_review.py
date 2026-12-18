import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import package_release
import release_review


class ReleaseReviewTests(unittest.TestCase):
    def fixture(self, root):
        target = "x86_64-pc-windows-msvc"
        incoming = root / "incoming" / target
        incoming.mkdir(parents=True)
        names = ["devnotify-cli-2.0.0-x86_64-pc-windows-msvc.zip", "DevNotify_2.0.0_x64-setup.exe"]
        for name in names:
            (incoming / name).write_bytes(name.encode())
        manifest = {
            "version": "2.0.0",
            "target": target,
            "artifacts": [{"name": name, "sha256": package_release.sha256(incoming / name)} for name in names],
        }
        (incoming / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
        notes = root / "notes.md"
        notes.write_text("Rust CLI release.", encoding="utf-8")
        return target, incoming, notes

    def test_prepare_and_verify(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            target, _, notes = self.fixture(root)
            output = root / "review"
            release_review.prepare(root / "incoming", output, "2.0.0", notes, [target])
            self.assertEqual(release_review.verify(output), 2)
            self.assertIn("## Downloads", (output / "RELEASE_NOTES.md").read_text(encoding="utf-8"))
            with self.assertRaises(ValueError):
                release_review.prepare(root / "incoming", output, "2.0.0", notes, [target])
            next(output.glob("*.zip")).write_bytes(b"changed")
            with self.assertRaises(ValueError):
                release_review.verify(output)

    def test_rejects_bad_input(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            target, incoming, notes = self.fixture(root)
            output = root / "review"
            with self.assertRaises(ValueError):
                release_review.prepare(root / "incoming", output, "3.0.0", notes, [target])
            with self.assertRaises(ValueError):
                release_review.prepare(root / "incoming", output, "2.0.0", notes, list(release_review.TARGETS))
            manifest_path = incoming / "manifest.json"
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            manifest["artifacts"][0]["name"] = "../outside.zip"
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
            with self.assertRaises(ValueError):
                release_review.prepare(root / "incoming", output, "2.0.0", notes, [target])
            self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
