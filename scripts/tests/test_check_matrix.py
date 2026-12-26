import contextlib
import copy
import io
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

SCRIPTS_DIR = Path(__file__).resolve().parents[1]
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR / "capability-matrix"))
import check_matrix

TRACKED_FILES = (
    check_matrix.MATRIX_RELATIVE,
    check_matrix.DOCS_RELATIVE,
    Path("scripts/capability-matrix/discover.ps1"),
    Path("scripts/capability-matrix/run-scenario.ps1"),
)


class CapabilityMatrixTests(unittest.TestCase):
    def make_repo(self, directory):
        root = Path(directory)
        for relative in TRACKED_FILES:
            target = root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(REPO_ROOT / relative, target)
        return root

    def load_fixture(self, root):
        return copy.deepcopy(check_matrix.load_matrix(root / check_matrix.MATRIX_RELATIVE))

    def run_main(self, argv):
        stdout = io.StringIO()
        stderr = io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = check_matrix.main(argv)
        return code, stdout.getvalue(), stderr.getvalue()

    def test_repository_matrix_and_docs_are_valid(self):
        matrix = check_matrix.load_matrix(REPO_ROOT / check_matrix.MATRIX_RELATIVE)
        check_matrix.validate_matrix(matrix, REPO_ROOT)
        check_matrix.validate_docs(matrix, REPO_ROOT / check_matrix.DOCS_RELATIVE, REPO_ROOT)
        self.assertEqual([agent["id"] for agent in matrix["agents"]], list(check_matrix.AGENT_IDS))
        for agent in matrix["agents"]:
            self.assertEqual(set(agent["capabilities"]), set(check_matrix.CAPABILITIES))
            for capability, entry in agent["capabilities"].items():
                self.assertIn(entry["status"], check_matrix.STATUSES, capability)
                self.assertTrue(entry["evidence"].strip())
                self.assertTrue(entry["fallback"].strip())

    def test_cli_validates_and_updates_stale_docs(self):
        with tempfile.TemporaryDirectory() as temp:
            root = self.make_repo(temp)
            code, stdout, stderr = self.run_main(["--root", str(root)])
            self.assertEqual(code, 0, stderr)
            self.assertIn("5 agents, 30 capability ratings", stdout)
            self.assertIn("docs in sync", stdout)

            matrix = self.load_fixture(root)
            matrix["agents"][0]["capabilities"]["start"]["evidence"] += " Refreshed evidence."
            matrix_path = root / check_matrix.MATRIX_RELATIVE
            matrix_path.write_text(json.dumps(matrix, indent=2) + "\n", encoding="utf-8")

            with self.assertRaisesRegex(check_matrix.MatrixError, "out of sync"):
                check_matrix.validate_docs(matrix, root / check_matrix.DOCS_RELATIVE, root)
            code, _, stderr = self.run_main(["--root", str(root)])
            self.assertEqual(code, 1)
            self.assertIn("out of sync", stderr)
            code, stdout, stderr = self.run_main(["--root", str(root), "--update-docs"])
            self.assertEqual(code, 0, stderr)
            self.assertIn("docs in sync", stdout)
            updated = (root / check_matrix.DOCS_RELATIVE).read_text(encoding="utf-8")
            self.assertIn("Refreshed evidence.", updated)

    def test_requires_all_agents_and_capabilities(self):
        with tempfile.TemporaryDirectory() as temp:
            root = self.make_repo(temp)
            matrix = self.load_fixture(root)

            missing_agent = copy.deepcopy(matrix)
            missing_agent["agents"].pop()
            with self.assertRaisesRegex(check_matrix.MatrixError, "exactly 5 agents"):
                check_matrix.validate_matrix(missing_agent, root)

            unknown_agent = copy.deepcopy(matrix)
            unknown_agent["agents"][0]["id"] = "other"
            with self.assertRaisesRegex(check_matrix.MatrixError, "Unknown agent id"):
                check_matrix.validate_matrix(unknown_agent, root)

            duplicate = copy.deepcopy(matrix)
            duplicate["agents"][1]["id"] = "codex"
            with self.assertRaisesRegex(check_matrix.MatrixError, "Duplicate agent id"):
                check_matrix.validate_matrix(duplicate, root)

            reordered = copy.deepcopy(matrix)
            reordered["agents"][0], reordered["agents"][1] = reordered["agents"][1], reordered["agents"][0]
            with self.assertRaisesRegex(check_matrix.MatrixError, "Agent order"):
                check_matrix.validate_matrix(reordered, root)

            missing_capability = copy.deepcopy(matrix)
            del missing_capability["agents"][0]["capabilities"]["approve"]
            with self.assertRaisesRegex(check_matrix.MatrixError, "must define exactly"):
                check_matrix.validate_matrix(missing_capability, root)

            extra_capability = copy.deepcopy(matrix)
            extra_capability["agents"][0]["capabilities"]["rewind"] = {
                "status": "unverified",
                "evidence": "Extra capability evidence text.",
                "fallback": "Native client fallback.",
            }
            with self.assertRaisesRegex(check_matrix.MatrixError, "must define exactly"):
                check_matrix.validate_matrix(extra_capability, root)

    def test_rejects_invalid_status_and_missing_fields(self):
        with tempfile.TemporaryDirectory() as temp:
            root = self.make_repo(temp)
            base = self.load_fixture(root)
            mutations = (
                (lambda m: m["agents"][0]["capabilities"]["start"].update(status="pass"),
                 "status is invalid"),
                (lambda m: m["agents"][0]["capabilities"]["start"].update(evidence=" short "),
                 "evidence must be a string"),
                (lambda m: m["agents"][0]["capabilities"]["start"].update(fallback=" short "),
                 "fallback must be a string"),
                (lambda m: m["agents"][0]["surface"].update(version="latest"),
                 "is not a version"),
                (lambda m: m["agents"][0]["surface"].update(installed=False),
                 "installed must be true"),
                (lambda m: m["agents"][0]["scenario"].update(agent="other"),
                 "scenario.agent must match"),
                (lambda m: m["agents"][3]["surface"]["components"][0].update(version="dev"),
                 "surface.components\\[0\\].version is invalid"),
                (lambda m: m["status_rubric"].pop("limited"),
                 "status_rubric must define exactly"),
                (lambda m: m["capability_definitions"].pop("approve"),
                 "capability_definitions must define exactly"),
                (lambda m: m.update(verified_on="26-12-2026"),
                 "YYYY-MM-DD"),
            )
            for mutate, message in mutations:
                matrix = copy.deepcopy(base)
                mutate(matrix)
                with self.subTest(message=message):
                    with self.assertRaisesRegex(check_matrix.MatrixError, message):
                        check_matrix.validate_matrix(matrix, root)

    def test_rejects_forbidden_content(self):
        forbidden = (
            ("C:\\Users\\alice\\codex", "Windows user-profile path"),
            ("/home/alice/.config", "Linux user-profile path"),
            ("AppData\\Local\\Temp\\probe", "temporary user path"),
            ("server password s3cr3tvalue", "server credential label"),
            ("installationId 12345678", "installation identifier"),
            ("Authorization: Basic YWJjZA==", "HTTP Basic credential"),
            ("session ses_abcdefghijklmnop", "OpenCode resource identifier"),
            ("password=hunter2pass", "credential assignment"),
            ("Bearer abcdefghijklmnop", "bearer credential"),
            ("key sk-abcdefghijklmnopqrstuvwxyz", "API secret key"),
            ("token ghp_" + "A" * 24, "GitHub token"),
            ("host DESKTOP-1A2B3C4", "Windows hostname"),
            ("host buildbox.local", "mDNS hostname"),
        )
        with tempfile.TemporaryDirectory() as temp:
            root = self.make_repo(temp)
            base = self.load_fixture(root)
            for text, description in forbidden:
                matrix = copy.deepcopy(base)
                matrix["agents"][0]["capabilities"]["observe"]["evidence"] += " " + text
                with self.subTest(description=description):
                    with self.assertRaisesRegex(check_matrix.MatrixError, description):
                        check_matrix.validate_matrix(matrix, root)

            docs_path = root / check_matrix.DOCS_RELATIVE
            docs_path.write_text(
                docs_path.read_text(encoding="utf-8") + "\nSee C:\\Users\\alice\\notes.\n",
                encoding="utf-8",
            )
            with self.assertRaisesRegex(check_matrix.MatrixError, "Windows user-profile path"):
                check_matrix.validate_docs(base, docs_path, root)
            with self.assertRaisesRegex(check_matrix.MatrixError, "Windows user-profile path"):
                check_matrix.update_docs(base, docs_path)

    def test_validates_scenario_script_references(self):
        with tempfile.TemporaryDirectory() as temp:
            root = self.make_repo(temp)
            matrix = self.load_fixture(root)

            outside = copy.deepcopy(matrix)
            outside["discovery_script"] = "../outside.ps1"
            with self.assertRaisesRegex(check_matrix.MatrixError, "repository-relative path"):
                check_matrix.validate_matrix(outside, root)

            (root / "scripts/capability-matrix/discover.ps1").unlink()
            with self.assertRaisesRegex(check_matrix.MatrixError, "Missing discovery script"):
                check_matrix.validate_matrix(matrix, root)

        with tempfile.TemporaryDirectory() as temp:
            root = self.make_repo(temp)
            matrix = self.load_fixture(root)
            (root / "scripts/capability-matrix/run-scenario.ps1").write_text(
                "# no agents implemented here\n", encoding="utf-8"
            )
            with self.assertRaisesRegex(check_matrix.MatrixError, "does not implement agent 'codex'"):
                check_matrix.validate_matrix(matrix, root)

    def test_docs_markers_and_generated_block(self):
        with tempfile.TemporaryDirectory() as temp:
            root = self.make_repo(temp)
            matrix = self.load_fixture(root)
            docs_path = root / check_matrix.DOCS_RELATIVE
            original = docs_path.read_text(encoding="utf-8")

            docs_path.write_text("# missing markers\n", encoding="utf-8")
            with self.assertRaisesRegex(check_matrix.MatrixError, "exactly one"):
                check_matrix.validate_docs(matrix, docs_path, root)

            docs_path.write_text(original.replace(check_matrix.END_MARKER, ""), encoding="utf-8")
            with self.assertRaisesRegex(check_matrix.MatrixError, "exactly one"):
                check_matrix.validate_docs(matrix, docs_path, root)

            docs_path.write_text(original, encoding="utf-8")
            rendered = check_matrix.render_markdown(matrix)
            self.assertEqual(rendered.count("### Capability overview"), 1)
            self.assertEqual(rendered.count("Reproduce:"), len(check_matrix.AGENT_IDS))
            for agent in matrix["agents"]:
                self.assertIn(f"### {agent['name']}", rendered)
            for capability in check_matrix.CAPABILITIES:
                self.assertIn(f"| `{capability}` |", rendered)

            changed = copy.deepcopy(matrix)
            changed["agents"][2]["capabilities"]["resume"]["status"] = "unverified"
            with self.assertRaisesRegex(check_matrix.MatrixError, "out of sync"):
                check_matrix.validate_docs(changed, docs_path, root)
            check_matrix.update_docs(changed, docs_path)
            check_matrix.validate_docs(changed, docs_path, root)

    def test_main_reports_missing_matrix(self):
        with tempfile.TemporaryDirectory() as temp:
            code, _, stderr = self.run_main(["--root", temp])
            self.assertEqual(code, 1)
            self.assertIn("ERROR:", stderr)


if __name__ == "__main__":
    unittest.main()
