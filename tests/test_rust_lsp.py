"""Prove the LSP gate detects feature-gated errors, rather than only starting a server."""
from contextlib import redirect_stdout
import importlib.util
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location('rust_lsp', ROOT / 'scripts/check_rust_lsp.py')
lsp = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(lsp)


class RustLspContracts(unittest.TestCase):
    def fake_client(self, messages):
        client = object.__new__(lsp.Client)
        client.sequence = 0
        client.deadline = lsp.time.monotonic() + 5
        client.send = Mock()
        client.read = Mock(side_effect=messages)
        client.dispatch = Mock()
        return client

    def test_cancelled_diagnostics_retry_with_new_id_then_retain_real_diagnostics(self):
        failure = dict(severity=1, message='Unresolved module')
        for data in (None, dict(retriggerRequest=True)):
            with self.subTest(data=data), patch.object(lsp.time, 'sleep'):
                client = self.fake_client([
                    dict(id=1, error=dict(code=-32802, data=data)),
                    dict(method='experimental/serverStatus', params=dict(quiescent=True)),
                    dict(id=2, result=dict(kind='full', items=[failure])),
                ])
                report = client.request('textDocument/diagnostic', dict(textDocument=dict(uri='file:///fixture.rs')))
                self.assertEqual(report['items'], [failure])
                self.assertEqual([call.args[0]['id'] for call in client.send.call_args_list], [1, 2])
                client.dispatch.assert_called_once()

    def test_repeated_cancellation_or_other_errors_never_become_success(self):
        cases = [
            ('textDocument/diagnostic', -32802, dict(retriggerRequest=True), 4),
            ('textDocument/diagnostic', -32802, dict(retriggerRequest=False), 1),
            ('textDocument/diagnostic', -32802, 'malformed', 1),
            ('textDocument/diagnostic', -32603, dict(retriggerRequest=True), 1),
            ('initialize', -32802, dict(retriggerRequest=True), 1),
        ]
        for method, code, data, count in cases:
            with self.subTest(method=method, code=code, data=data), patch.object(lsp.time, 'sleep'):
                client = self.fake_client([dict(id=i + 1, error=dict(code=code, data=data)) for i in range(count)])
                with self.assertRaises(lsp.LspError):
                    client.request(method, {})
                self.assertEqual(client.send.call_count, count)
        client = self.fake_client([])
        client.deadline = 0
        with self.assertRaisesRegex(lsp.LspError, 'incomplete'):
            client.request('textDocument/diagnostic', {})
        client.send.assert_not_called()

    def test_real_lsp_detects_error_in_nondefault_feature_and_accepts_repaired_file(self):
        with tempfile.TemporaryDirectory(prefix='gsa-lsp-test-') as directory:
            root = Path(directory)
            (root / 'src').mkdir()
            (root / 'Cargo.toml').write_text(
                '[package]\nname = "lsp-check-fixture"\nversion = "0.1.0"\nedition = "2024"\n'
                '[features]\ndefault = []\ndesktop = []\n')
            for name in ('rust-toolchain.toml', 'rust-analyzer.toml'):
                (root / name).write_bytes((ROOT / name).read_bytes())
            source = root / 'src/lib.rs'
            source.write_text('#[cfg(feature = "desktop")]\nmod missing_lsp_check_module;\n')
            subprocess.run(['cargo', 'generate-lockfile', '--offline'], cwd=root,
                           check=True, capture_output=True, timeout=30)
            # Cargo succeeds with default features: only all-feature analysis can
            # find this missing module. No application source is modified.
            subprocess.run(['cargo', 'check', '--locked', '--offline'], cwd=root,
                           check=True, capture_output=True, timeout=30)
            broken = source.read_bytes()
            output = io.StringIO()
            with redirect_stdout(output):
                self.assertEqual(lsp.check(root, [source], 60), 1)
            self.assertIn('missing_lsp_check_module', output.getvalue())
            self.assertEqual(source.read_bytes(), broken)

            module = root / 'src/missing_lsp_check_module.rs'
            module.write_text('pub fn present() {}\n')
            output = io.StringIO()
            with redirect_stdout(output):
                self.assertEqual(lsp.check(root, [source, module], 60), 0)
            self.assertIn('2 files checked; 0 errors/warnings', output.getvalue())

    def test_timeout_and_eof_never_count_as_successful_analysis(self):
        with tempfile.TemporaryFile() as log:
            client = lsp.Client(ROOT, {}, log, timeout=0)
            try:
                with self.assertRaisesRegex(lsp.LspError, 'incomplete'):
                    client.read()
            finally:
                client.close()
            client = lsp.Client(ROOT, {}, log, timeout=5)
            try:
                client.process.kill()
                with self.assertRaisesRegex(lsp.LspError, 'before completing'):
                    client.read()
            finally:
                client.close()


if __name__ == '__main__':
    unittest.main()
