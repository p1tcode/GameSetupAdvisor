"""Unmodified Rust behavioral results via a supported unittest RED reporter."""
from pathlib import Path
import subprocess
import unittest


class CollectionProgress(unittest.TestCase):
    def run_rust(self, package, name):
        result = subprocess.run(
            ['cargo', 'test', '--locked', '-p', package, '--lib', name, '--', '--exact', '--nocapture'],
            cwd=Path(__file__).resolve().parents[1], stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT, text=True, timeout=120)
        self.assertIn('running 1 test', result.stdout, result.stdout)
        self.assertEqual(result.returncode, 0, result.stdout)

    def test_real_collection_boundaries(self):
        self.run_rust('gsa-collect', 'collection::tests::observer_records_real_guarded_work_and_preserves_report')

    def test_blocked_excludes_collection(self):
        self.run_rust('gsa-collect', 'collection::tests::blocked_observer_never_claims_evidence_work')

    def test_nonblocking_progress(self):
        self.run_rust('gsa-workspace', 'progress_tests::progress_is_coalesced_nonblocking_and_terminal_is_independent')

    def test_event_driven_clock(self):
        self.run_rust('gsa-workspace', 'progress_tests::elapsed_and_stage_are_event_driven_and_freeze_on_terminal_delivery')


if __name__ == '__main__':
    unittest.main(verbosity=2)
