"""Supported unittest report around the compiled Rust dispatcher assertion.

The original cargo output is preserved; build/zero-discovery faults are not RED.
"""
from pathlib import Path
import subprocess
import unittest


class SharedDispatch(unittest.TestCase):
    def test_recognized_worker_never_falls_through(self):
        name = 'shared_dispatch_fails_closed_and_leaves_ordinary_os_arguments_alone'
        result = subprocess.run(
            ['cargo', 'test', '--locked', '-p', 'gsa-desktop', '--features', 'desktop', '--test',
             'desktop_worker_contract', name, '--', '--exact', '--nocapture'],
            cwd=Path(__file__).resolve().parents[1], stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT, text=True, timeout=120)
        self.assertIn('running 1 test', result.stdout, result.stdout)
        self.assertEqual(result.returncode, 0, result.stdout)


if __name__ == '__main__':
    unittest.main(verbosity=2)
