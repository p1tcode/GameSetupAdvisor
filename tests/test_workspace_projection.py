"""Unittest reporter for the real Rust projection assertions (also enforces discovery).

Rust's console format is not supported by the execution RED-evidence classifier.
This adapter preserves that output in an ordinary unittest assertion; it never
rewrites Rust results or treats a failed compilation as an expected test failure.
"""
import os
from pathlib import Path
import subprocess
import unittest


class WorkspaceProjection(unittest.TestCase):
    def test_five_group_projection(self):
        target = (['--features', 'desktop', '--bin', 'gsadvisor-desktop']
                  if os.environ.get('GSA_TEST_INLINE_WORKSPACE') == '1' else ['--lib'])
        result = subprocess.run(['cargo', 'test', '--locked', *target, 'workspace::tests::',
                                 '--', '--nocapture'], cwd=Path(__file__).resolve().parents[1],
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                text=True, timeout=120)
        self.assertIn('running 3 tests', result.stdout, result.stdout)
        self.assertEqual(result.returncode, 0, result.stdout)


if __name__ == '__main__':
    unittest.main(verbosity=2)
