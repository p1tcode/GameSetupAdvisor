"""Preserve the actual Rust contract report in a classifier-supported unittest run."""
import os
from pathlib import Path
import subprocess
import unittest


class WorkspaceContract(unittest.TestCase):
    def test_planned_workspace_behavior(self):
        case = os.environ.get("GSA_TEST_WORKSPACE_CASE", "library_")
        result = subprocess.run(
            ["cargo", "test", "--locked", "-p", "gsa-cli", "--test", "workspace_contract", case, "--", "--nocapture"],
            cwd=Path(__file__).resolve().parent.parent,
            capture_output=True, text=True, timeout=120,
        )
        report = result.stdout + result.stderr
        self.assertIn("running ", report, report)
        self.assertNotIn("running 0 tests", report, report)
        self.assertEqual(result.returncode, 0, report)


if __name__ == "__main__":
    unittest.main(verbosity=2)
