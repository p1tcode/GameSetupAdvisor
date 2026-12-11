"""Unittest reporter for the real Rust projection assertions (also enforces discovery).

Rust's console format is not supported by the execution RED-evidence classifier.
This adapter preserves that output in an ordinary unittest assertion; it never
rewrites Rust results or treats a failed compilation as an expected test failure.
"""
from pathlib import Path
import subprocess
import unittest


class WorkspaceProjection(unittest.TestCase):
    def test_five_group_projection(self):
        result = subprocess.run([
            'cargo', 'test', '--locked', '-p', 'gsa-workspace', '--lib', 'tests::',
            '--', '--skip', '::tests::', '--skip', '_cross_tests::',
            '--skip', 'progress_tests::', '--skip', 'gap_source_tests::',
            '--skip', 'm2_tests::', '--nocapture',
        ], cwd=Path(__file__).resolve().parents[1],
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                text=True, timeout=120)
        self.assertIn('running 4 tests', result.stdout, result.stdout)
        self.assertEqual(result.returncode, 0, result.stdout)


if __name__ == '__main__':
    unittest.main(verbosity=2)
