"""Display-free observer contracts; synthetic protocol tokens are NOT native proof.

Run: python3 -B -m unittest discover -s tests -p test_wayland_publication.py -v
Real-driver controls replace only accessibility with a non-GI seam and use real
owned inert processes, logs, pipes, threads, inotify and fixture fingerprints.
"""
from contextlib import ExitStack, redirect_stdout
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

SOURCE = Path(__file__).resolve().parents[1] / 'scripts/diagnose_wayland_publication.py'
SPEC = importlib.util.spec_from_file_location('publication', SOURCE)
p = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(p)
FIXTURE = Path(__file__).resolve().parent / 'fixtures/desktop/publication_emitter.py'
SECRET = '/invented/private/PRIVATE_OBSERVER_ERROR'


def until(predicate):
    deadline = time.monotonic() + 2
    while not predicate():
        if time.monotonic() >= deadline:
            raise AssertionError('Local fixture readiness deadline')
        time.sleep(.002)


def control(case):
    """A fresh control process owns all monkeypatches and synthetic children."""
    d = p.driver
    captures, fingerprints, closed = [], [], []
    primary = RuntimeError(SECRET)
    release = threading.Event()
    held_write = []
    output = io.StringIO()
    result = dict(case=case, primary_preserved=False, join_sink_open=False,
                  reaped_before_join=False, emergency_cleanup=False)
    original_environment, original_cwd = dict(os.environ), Path.cwd()
    started = time.monotonic()

    class ControlledCapture(p.Capture):
        def __init__(self, *args):
            super().__init__(*args)
            captures.append(self)

        def drain(self):
            if case == 'delayed':
                if not release.wait(2):
                    raise AssertionError('Local reader gate expired')
            if case == 'pipe':
                self.child.stderr.close()
            if case == 'held-pipe':
                # Only an owned artificial writer keeps this reader from EOF.
                self.child.stderr.close()
                read, write = os.pipe()
                held_write.append(write)
                self.child.stderr = os.fdopen(read, 'rb')
            super().drain()

        def join_reader(self):
            result['join_sink_open'] = not self.log.closed
            result['reaped_before_join'] = self.child is None or self.child.returncode is not None
            release.set()
            return super().join_reader()

    class SyntheticObserver(p.DiagnosticObserver):
        def __init__(self, pid, capture):
            # Deliberately no GI, AT-SPI or external accessibility initialization.
            self.pid, self.capture = pid, capture
            self.confirmation_trace = None
            self.counts = dict(nodes=0)

        def _snapshot(self, deadline):
            runtime = Path(os.environ['XDG_RUNTIME_DIR'])
            if case not in ('pipe', 'held-pipe'):
                (runtime / 'emit').touch()
                until(lambda: (runtime / 'ready').exists())
                if case in ('parser', 'privacy', 'partial', 'collision'):
                    until(lambda: self.capture.reader_error is not None)
                elif case != 'delayed':
                    until(lambda: self.capture.facts.counts['frame_done'] == 1)
            # Stop BEFORE Assess/worker/action. Every driver control is meant to
            # fail with this primary (unless a pre-snapshot pipe/startup fault).
            raise primary

    class Config(p.Configuration):
        capture_type = ControlledCapture
        observer_type = SyntheticObserver

    try:
        with tempfile.TemporaryDirectory(prefix='gsa-publication-test-', dir='/tmp/opencode') as directory:
            sandbox = Path(directory)
            env = d.private_environment(sandbox, None)
            binary = sandbox / 'runtime/emitter'
            shutil.copyfile(FIXTURE, binary)
            binary.chmod(0o600 if case == 'startup' else 0o700)
            expected = hashlib.sha256(binary.read_bytes()).hexdigest()
            env.update(GDK_BACKEND='wayland', PUBLICATION_FIXTURE='parser' if case == 'collision' else case)
            os.environ.clear()
            os.environ.update(env)
            os.chdir(sandbox)
            config = Config(expected)
            with ExitStack() as stack:
                if case == 'thread-start':
                    stack.enter_context(patch.object(p.threading.Thread, 'start', side_effect=primary))
                original_failure = d.failure_diagnostic
                def failure(error):
                    result['primary_preserved'] = error is primary
                    return original_failure(error)
                stack.enter_context(patch.object(d, 'failure_diagnostic', failure))
                original_fingerprint = d.fingerprint
                def fingerprint(path):
                    value = original_fingerprint(path)
                    fingerprints.append(value)
                    return value
                stack.enter_context(patch.object(d, 'fingerprint', fingerprint))
                original_close = d.ReadWatch.close
                def close(watch):
                    original_close(watch)
                    closed.append(True)
                    if case == 'collision' and len(closed) == 1:
                        raise OSError(SECRET)  # real close THEN a controlled cleanup fault
                stack.enter_context(patch.object(d.ReadWatch, 'close', close))
                stack.enter_context(patch.object(sys, 'argv', ['local', '--internal', 'observer',
                    '--suite', 'lifecycle', '--case', 'assessment-quit', '--backend', 'wayland',
                    '--binary', str(binary)]))
                stack.enter_context(redirect_stdout(output))
                result['driver_exit'] = d.main(diagnostics=config)
            records = p.safe_diagnostics(output.getvalue())
            result['records'] = [json.loads(line[len(p.PREFIX):]) for line in records if line.startswith(p.PREFIX)]
            result['errors'] = [json.loads(line[len(p.ERROR_PREFIX):]) for line in records if line.startswith(p.ERROR_PREFIX)]
            result['driver_failure'] = d.safe_diagnostics(output.getvalue())
            result['payload_free'] = not any(s in output.getvalue() for s in (SECRET, *d.PRIVATE, str(sandbox)))
            result['watchers_closed'] = len(closed)
            result['unchanged_fixture'] = len(fingerprints) == 6 and fingerprints[:3] == fingerprints[3:]
            result['state_seconds'] = d.STATE_SECONDS
            result['children'] = sum(cap.child is not None for cap in captures)
            result['children_reaped'] = all(cap.child is None or cap.child.returncode is not None for cap in captures)
            result['identities_absent'] = all(cap.child is None or d.process_identity(cap.child.pid) is None for cap in captures)
            result['readers_joined'] = all(cap.thread is None or not cap.thread.is_alive() for cap in captures)
            result['pipes_closed'] = all(cap.child is None or cap.child.stderr.closed for cap in captures)
            result['duration_ms'] = round((time.monotonic() - started) * 1000)
            return result
    finally:
        # Reliable rescue also makes fault/mutation controls safe. Assertions
        # above distinguish normal cleanup from this emergency path.
        release.set()
        for fd in held_write:
            os.close(fd)
        for cap in captures:
            if cap.child is not None and cap.child.returncode is None:
                result['emergency_cleanup'] = True
                d.terminate_owned(cap.child)
            if cap.thread is not None and cap.thread.is_alive():
                result['emergency_cleanup'] = True
                cap.stop.set()
                cap.thread.join(timeout=2)
                assert not cap.thread.is_alive()
        os.chdir(original_cwd)
        os.environ.clear()
        os.environ.update(original_environment)


class IntegrationContracts(unittest.TestCase):
    def run_control(self, case):
        run = subprocess.run([str(p.driver.PYTHON), '-B', str(Path(__file__).resolve()), '--control', case],
                             env={'PATH': ''}, capture_output=True, timeout=10)
        self.assertEqual(run.returncode, 0, 'Local control harness failed (no native application ran)')
        value = json.loads(run.stdout)
        self.assertEqual(value['driver_exit'], 1)
        self.assertTrue(value['payload_free'])
        self.assertEqual(value['watchers_closed'], 2)
        self.assertTrue(value['unchanged_fixture'])
        self.assertEqual(value['state_seconds'], 15)
        for flag in ('children_reaped', 'identities_absent', 'readers_joined', 'pipes_closed',
                     'join_sink_open', 'reaped_before_join'):
            self.assertTrue(value[flag], flag)
        self.assertFalse(value['emergency_cleanup'])
        self.assertEqual(len(value['errors']), 1)
        return value

    def test_delayed_reader_finishes_before_sink_closes_and_preserves_primary(self):
        value = self.run_control('delayed')
        self.assertTrue(value['primary_preserved'])
        self.assertEqual(value['children'], 1)
        self.assertEqual(value['errors'][0]['reader'], None)
        self.assertEqual(value['errors'][0]['secondary'], [])
        self.assertEqual(value['records'][0]['counts']['frame_done'], 1)
        self.assertTrue(value['records'][0]['flags']['reader_eof'])
        self.assertTrue(value['records'][0]['flags']['backend_verified'])

    def test_real_capture_and_original_observer_failure(self):
        value = self.run_control('valid')
        self.assertTrue(value['primary_preserved'])
        self.assertEqual(value['records'][0]['counts']['frame_done'], 1)
        self.assertEqual(value['errors'][0]['secondary'], [])

    def test_reader_faults_stay_fatal_and_distinct_with_owned_cleanup(self):
        for case, stage in (('parser', 'protocol'), ('privacy', 'privacy'), ('partial', 'eof'), ('pipe', 'register')):
            with self.subTest(case=case):
                value = self.run_control(case)
                self.assertEqual(value['children'], 1)
                self.assertEqual(value['errors'][0]['reader']['stage'], stage)
                self.assertFalse(value['records'])
                if case != 'pipe':
                    self.assertTrue(value['primary_preserved'])

    def test_primary_reader_and_secondary_cleanup_failures_are_independent(self):
        value = self.run_control('collision')
        self.assertTrue(value['primary_preserved'])
        record = value['errors'][0]
        self.assertEqual(record['primary']['kinds'][0], 'RuntimeError')
        self.assertEqual(record['reader']['stage'], 'protocol')
        self.assertEqual(record['secondary'][0]['stage'], 'cleanup')
        self.assertEqual(record['secondary'][0]['kinds'], ['OSError', 'RuntimeError'])
        self.assertFalse(record['secondary'][0]['truncated'])

    def test_startup_failure_creates_no_child_or_thread_and_remains_fatal(self):
        value = self.run_control('startup')
        self.assertEqual(value['children'], 0)
        self.assertEqual(value['errors'][0]['primary']['stage'], 'startup')
        self.assertEqual(value['errors'][0]['primary']['kinds'][0], 'OSError')

    def test_retained_writer_cancels_within_bound_without_fabricating_eof(self):
        value = self.run_control('held-pipe')
        self.assertTrue(value['primary_preserved'])
        self.assertEqual(value['errors'][0]['reader']['stage'], 'eof')
        self.assertIn('join', [v['stage'] for v in value['errors'][0]['secondary']])
        self.assertFalse(value['records'])
        self.assertLess(value['duration_ms'], 4000)

    def test_thread_start_failure_reaps_child_even_before_driver_handoff(self):
        value = self.run_control('thread-start')
        self.assertEqual(value['children'], 1)
        self.assertTrue(value['primary_preserved'])
        self.assertEqual(value['errors'][0]['primary']['stage'], 'startup')


class CaptureContracts(unittest.TestCase):
    def test_stream_bounds_and_partial_eof_neighbors_fail_closed(self):
        for bound, sizes, field in ((8, (7, 8, 9), 'MAX_LINE'), (8, (7, 8, 9), 'MAX_BYTES')):
            for size in sizes:
                with self.subTest(field=field, size=size):
                    read, write = os.pipe()
                    cap = p.Capture(p.Configuration('a' * 64), SimpleNamespace(), Path('/synthetic'), io.BytesIO())
                    cap.child = SimpleNamespace(stderr=os.fdopen(read, 'rb'))
                    payload = b'a' * (size if field == 'MAX_LINE' else size - 1) + b'\n'
                    try:
                        os.write(write, payload)
                    finally:
                        os.close(write)
                    with patch.object(p, field, bound):
                        cap.drain()
                    self.assertTrue(cap.eof)
                    self.assertTrue(cap.child.stderr.closed)
                    self.assertEqual(cap.reader_error is not None, size > bound)
                    if size > bound:
                        self.assertEqual(cap.reader_error['stage'], 'bounds')
        for payload in (b'', b'x'):
            read, write = os.pipe()
            cap = p.Capture(p.Configuration('a' * 64), SimpleNamespace(), Path('/synthetic'), io.BytesIO())
            cap.child = SimpleNamespace(stderr=os.fdopen(read, 'rb'))
            try:
                os.write(write, payload)
            finally:
                os.close(write)
            cap.drain()
            self.assertEqual(cap.reader_error is not None, bool(payload))
            self.assertTrue(cap.eof and cap.child.stderr.closed)

    def test_fixed_tokens_publish_once_even_if_failure_precedes_backend(self):
        log = io.BytesIO()
        cap = p.Capture(p.Configuration('a' * 64), SimpleNamespace(), Path('/synthetic'), log)
        cap.failure_marker = True
        cap.publish()
        cap.tokens.append(b'GSA_DISPLAY_BACKEND=wayland')
        cap.publish()
        cap.publish()
        self.assertEqual(log.getvalue().count(b'GSA_DISPLAY_BACKEND=wayland'), 1)
        self.assertEqual(log.getvalue().count(b'Desktop operation failed.'), 1)

    def exercise(self, mode='valid', *, body_error=None, intervention='baseline'):
        output, result = io.StringIO(), {}
        cap = None
        with tempfile.TemporaryDirectory(prefix='gsa-capture-test-', dir='/tmp/opencode') as directory:
            root = Path(directory)
            env = p.driver.private_environment(root, None)
            env.update(GDK_BACKEND='wayland', PUBLICATION_FIXTURE=mode)
            binary = root / 'runtime/emitter'
            shutil.copyfile(FIXTURE, binary)
            binary.chmod(0o700)
            config = p.Configuration(hashlib.sha256(binary.read_bytes()).hexdigest(), intervention)
            args = SimpleNamespace(binary=str(binary), backend='wayland')
            try:
                with patch.dict(os.environ, env, clear=True), redirect_stdout(output), \
                        tempfile.TemporaryFile() as log, config.capture(args, root, log) as cap:
                    child = cap.launch()
                    (root / 'runtime/emit').touch()
                    until(lambda: (root / 'runtime/ready').exists())
                    if mode in ('parser', 'privacy', 'partial'):
                        until(lambda: cap.reader_error is not None)
                    elif mode != 'empty':
                        until(lambda: cap.facts.counts['frame_done'] == 1)
                    # A parsing/privacy fault must not close a live producer's
                    # pipe; keep draining until ordinary owned termination.
                    result['producer_live'] = child.poll() is None
                    result['parent_env_clean'] = 'WAYLAND_DEBUG' not in os.environ and 'GDK_DEBUG' not in os.environ
                    if mode == 'valid':
                        with patch.object(cap, 'join_reader', wraps=cap.join_reader) as joined:
                            cap.publish()
                            joined.assert_not_called()  # no wait for EOF from a live child
                    p.driver.terminate_owned(child)
                    if body_error is not None:
                        raise body_error
            except BaseException as error:
                result['error'] = error
            finally:
                if cap is not None and cap.child is not None and cap.child.returncode is None:
                    p.driver.terminate_owned(cap.child)
                if cap is not None and cap.thread is not None and cap.thread.is_alive():
                    cap.stop.set()
                    cap.thread.join(timeout=2)
            self.assertIsNotNone(cap)
            self.assertIsNotNone(cap.child.returncode)
            self.assertIsNone(p.driver.process_identity(cap.child.pid))
            self.assertTrue(cap.child.stderr.closed)
            self.assertFalse(cap.thread.is_alive())
            self.assertTrue(result['producer_live'])
            self.assertTrue(result['parent_env_clean'])
            self.assertNotIn(SECRET, output.getvalue())
            result['records'] = [json.loads(line.split('=', 1)[1]) for line in p.safe_diagnostics(output.getvalue())]
            return result

    def test_real_reader_success_and_live_publish_do_not_wait_for_eof(self):
        result = self.exercise()
        self.assertNotIn('error', result)
        self.assertEqual(len(result['records']), 1)
        self.assertEqual(result['records'][0]['counts']['frame_done'], 1)
        self.assertTrue(result['records'][0]['flags']['reader_eof'])

    def test_reader_and_empty_backend_fail_without_an_existing_primary(self):
        for mode in ('parser', 'privacy', 'partial', 'empty'):
            with self.subTest(mode=mode):
                result = self.exercise(mode)
                self.assertIsInstance(result['error'], AssertionError)
                errors = [r for r in result['records'] if 'primary' in r]
                self.assertEqual(len(errors), 1)
                self.assertIsNone(errors[0]['primary'])
                if mode == 'empty':
                    self.assertEqual(errors[0]['secondary'][0]['stage'], 'application')
                else:
                    self.assertIsNotNone(errors[0]['reader'])

    def test_existing_primary_identity_is_preserved_when_collector_fails(self):
        primary = RuntimeError(SECRET)
        result = self.exercise('parser', body_error=primary)
        self.assertIs(result['error'], primary)
        self.assertEqual(result['records'][-1]['reader']['stage'], 'protocol')

    def test_no_vsync_is_child_local_and_only_a_diagnostic_condition(self):
        result = self.exercise(intervention='no-vsync')
        self.assertNotIn('error', result)
        self.assertEqual(result['records'][0]['mode'], 'no-vsync')


class TransportContracts(unittest.TestCase):
    def error_record(self):
        return dict(mode='baseline', expected_sha256='a' * 64, reader=None,
                    primary=p.error_info(RuntimeError(SECRET), 'observation'), secondary=[],
                    overflow=False, cleanup=dict.fromkeys(p.CLEANUP_FLAGS, True))

    def test_primary_type_context_bounds_and_private_payloads(self):
        self.assertIsNone(p.error_info(None, 'observation'))
        error = type('PRIVATE_ERROR_NAME', (Exception,), {})(SECRET)
        self.assertEqual(p.error_info(error, 'observation')['kinds'], ['Exception'])
        error.__context__ = error
        self.assertTrue(p.error_info(error, 'observation')['truncated'])
        for length in (3, 4, 5):
            error = None
            for _ in range(length):
                next_error = RuntimeError(SECRET)
                next_error.__context__ = error
                error = next_error
            value = p.error_info(error, 'observation')
            self.assertEqual(len(value['kinds']), min(4, length))
            self.assertEqual(value['truncated'], length > 4)
            self.assertNotIn(SECRET, json.dumps(value))

    def test_closed_transport_rejects_forged_duplicate_or_unbounded_data(self):
        good = self.error_record()
        self.assertEqual(len(p.safe_diagnostics(p.ERROR_PREFIX + json.dumps(good))), 1)
        variants = [dict(good, payload=SECRET), dict(good, expected_sha256=SECRET),
                    dict(good, primary=dict(stage=SECRET, kinds=['RuntimeError'], truncated=False)),
                    dict(good, secondary=[good['primary']] * 5), dict(good, overflow=1),
                    dict(good, primary=dict(stage='observation', kinds=[SECRET], truncated=False))]
        for value in variants:
            with self.subTest(value=value), self.assertRaises(AssertionError):
                p.safe_diagnostics(p.ERROR_PREFIX + json.dumps(value))
        for text in ('{' + 'x' * 4096, '{"mode":"baseline","mode":"baseline"}',
                     json.dumps(good) + '\n' + p.ERROR_PREFIX + json.dumps(good)):
            with self.assertRaises(AssertionError):
                p.safe_diagnostics(p.ERROR_PREFIX + text)

    def test_success_exit_cannot_launder_failure_record_or_wrong_provenance(self):
        config = p.Configuration('a' * 64)
        text = p.ERROR_PREFIX + json.dumps(self.error_record())
        self.assertEqual(len(config.forward(text, 1)), 1)
        # Supply otherwise complete positive evidence so a missing-cleanup
        # rejection cannot mask a broken error-record/exit-code guard.
        positive = dict(mode='baseline', expected_sha256='a' * 64, stage='app-cleanup',
                        counts=dict.fromkeys(p.COUNTERS, 0), flags=dict.fromkeys(p.FLAGS, False))
        positive['counts'].update(toplevels=1, configures=1, acks=1, commits=2,
                                  buffer_commits=1, frame_requests=1, frame_done=1)
        for key in (*p.CLEANUP_FLAGS, 'reader_eof'):
            positive['flags'][key] = True
        complete = p.PREFIX + json.dumps(positive)
        self.assertEqual(len(config.forward(complete, 0)), 1)
        self.assertEqual(len(config.forward(complete + '\n' + text, 1)), 2)
        with self.assertRaises(AssertionError):
            config.forward(complete + '\n' + text, 0)
        with self.assertRaises(AssertionError):
            p.Configuration('b' * 64).forward(text, 1)
        with self.assertRaises(AssertionError):
            config.forward('', 0)

    def test_success_requires_reader_eof_and_complete_cleanup_not_just_flags_present(self):
        record = dict(mode='baseline', expected_sha256='a' * 64, stage='app-cleanup',
                      counts=dict.fromkeys(p.COUNTERS, 0), flags=dict.fromkeys(p.FLAGS, True))
        config = p.Configuration('a' * 64)
        self.assertEqual(len(config.forward(p.PREFIX + json.dumps(record), 0)), 1)
        for key in ('reader_eof', 'reader_joined', 'pipe_closed', 'app_reaped', 'backend_verified', 'artifact_unchanged'):
            with self.subTest(key=key):
                record['flags'][key] = False
                with self.assertRaises(AssertionError):
                    config.forward(p.PREFIX + json.dumps(record), 0)
                record['flags'][key] = True

    def test_count_type_boundaries_and_unknown_flags_cannot_forge_frames(self):
        record = dict(mode='baseline', expected_sha256='a' * 64, stage='before-close',
                      counts=dict.fromkeys(p.COUNTERS, 0), flags=dict.fromkeys(p.FLAGS, False))
        for count in (0, 1, 999999, 1000000):
            record['counts']['frame_done'] = count
            self.assertEqual(len(p.safe_diagnostics(p.PREFIX + json.dumps(record))), 1)
        for count in (-1, 1000001, True, SECRET):
            record['counts']['frame_done'] = count
            with self.assertRaises(AssertionError):
                p.safe_diagnostics(p.PREFIX + json.dumps(record))
        record['counts']['frame_done'] = 0
        record['flags']['private'] = SECRET
        with self.assertRaises(AssertionError):
            p.safe_diagnostics(p.PREFIX + json.dumps(record))

    def test_local_error_slots_overflow_is_bounded_and_fatal(self):
        config = p.Configuration('a' * 64)
        cap = p.Capture(config, SimpleNamespace(), Path('/synthetic'), io.BytesIO())
        for _ in range(5):
            cap.add_secondary(RuntimeError(SECRET), 'cleanup')
        self.assertEqual(len(cap.secondary), 4)
        self.assertTrue(cap.overflow)
        with self.assertRaises(AssertionError):
            cap.check()
        self.assertNotIn(SECRET, repr(cap.secondary))


class ProtocolContracts(unittest.TestCase):
    def wire(self, text, outgoing=True):
        return ('[00:00:01.1] {Default Queue} ' + ('-> ' if outgoing else '') + text).encode()

    def configured(self):
        facts = p.ProtocolFacts()
        for text in ('wl_compositor#4.create_surface(new id wl_surface#10)',
                     'xdg_wm_base#5.get_xdg_surface(new id xdg_surface#11, wl_surface#10)',
                     'xdg_surface#11.get_toplevel(new id xdg_toplevel#12)', 'wl_surface#10.commit()'):
            facts.line(self.wire(text))
        facts.line(self.wire('xdg_surface#11.configure(23)', False))
        facts.line(self.wire('xdg_surface#11.ack_configure(23)'))
        return facts

    def test_only_matched_committed_toplevel_callback_is_frame_progress(self):
        f = self.configured()
        f.line(self.wire('wl_callback#99.done(1)', False))  # unrelated display sync
        f.line(self.wire('wl_surface#20.frame(new id wl_callback#21)'))  # cursor
        f.line(self.wire('wl_callback#21.done(1)', False))
        self.assertEqual(f.counts['frame_done'], 0)
        f.line(self.wire('wl_surface#10.attach(wl_buffer#30, 0, 0)'))
        f.line(self.wire('wl_surface#10.frame(new id wl_callback#31)'))
        self.assertFalse(f.buffer)
        f.line(self.wire('wl_surface#10.commit()'))
        self.assertTrue(f.buffer)
        self.assertEqual(f.counts['frame_done'], 0)
        f.line(self.wire('wl_callback#31.done(1)', False))
        self.assertEqual(f.counts['frame_done'], 1)
        f.line(self.wire('wl_surface#10.attach(nil, 0, 0)'))
        f.line(self.wire('wl_surface#10.commit()'))
        self.assertFalse(f.buffer)

    def test_uncommitted_callback_unacked_buffer_and_unknown_shape_are_fatal(self):
        f = self.configured()
        f.line(self.wire('wl_surface#10.frame(new id wl_callback#31)'))
        with self.assertRaises(AssertionError):
            f.line(self.wire('wl_callback#31.done(1)', False))
        f = self.configured()
        f.acked = False
        f.line(self.wire('wl_surface#10.attach(wl_buffer#30, 0, 0)'))
        with self.assertRaises(AssertionError):
            f.line(self.wire('wl_surface#10.commit()'))
        with self.assertRaises(AssertionError):
            f.line(b'[123.4] unknown-private-shape')

    def test_ignored_payloads_are_not_retained_and_legacy_format_is_supported(self):
        f = p.ProtocolFacts()
        f.line(self.wire('xdg_toplevel#10.set_title("' + SECRET + '")'))
        self.assertNotIn(SECRET, repr(vars(f)))
        f.line(b'[123.4] -> wl_compositor@4.create_surface(new id wl_surface@10)')
        self.assertEqual(len(f.surfaces), 1)


class WiringContracts(unittest.TestCase):
    def test_observation_deadline_action_and_primary_api_error_are_unchanged(self):
        observer = p.DiagnosticObserver.__new__(p.DiagnosticObserver)
        observer.capture = Mock()
        observer.confirmation_trace = None
        deadline, rows = object(), object()
        with patch.object(p.driver.Observer, 'snapshot', return_value=rows) as snapshot:
            self.assertIs(observer.snapshot(deadline), rows)
            snapshot.assert_called_once_with(deadline)
        with patch.object(p.driver.Observer, 'activate') as activate:
            observer.activate(rows, 'Close', ('button',))
            activate.assert_called_once_with(rows, 'Close', ('button',))
            observer.capture.mark.assert_called_once_with('before-close')
        primary, secondary = RuntimeError(SECRET), OSError(SECRET)
        observer.confirmation_trace = object()
        observer.capture.mark.side_effect = secondary
        with patch.object(p.driver.Observer, 'wait', side_effect=primary) as wait:
            with self.assertRaises(RuntimeError) as raised:
                observer.wait('predicate', 'label', required_positive=True)
            self.assertIs(raised.exception, primary)
            wait.assert_called_once_with('predicate', 'label', required_positive=True)
            observer.capture.add_secondary.assert_called_once_with(secondary, 'mark')

    def test_explicit_private_entrypoint_and_finite_config_are_forwarded(self):
        config = p.Configuration('a' * 64)
        self.assertEqual(config.environment(), dict(GSA_PUBLICATION_MODE='baseline', GSA_PUBLICATION_SHA256='a' * 64))
        d = p.driver
        with ExitStack() as stack:
            stack.enter_context(patch.object(d, 'private_environment', return_value={}))
            stack.enter_context(patch.object(d, 'private_bus_config', return_value=SOURCE))
            stack.enter_context(patch.object(d, 'tool', return_value='/synthetic/tool'))
            run = stack.enter_context(patch.object(d, 'bounded_run', return_value=(1, '')))
            with self.assertRaises(AssertionError):
                d.launch_case(SOURCE, 'wayland', 'assessment-quit', None, 'lifecycle', diagnostics=config)
            argv = run.call_args.args[0]
            self.assertIn(str(config.entrypoint), argv)
            self.assertNotIn(str(d.SCRIPT), argv)
            env = run.call_args.kwargs['env']
            self.assertEqual(env['GSA_PUBLICATION_SHA256'], 'a' * 64)
            self.assertNotIn('GDK_DEBUG', env)
            self.assertNotIn('WAYLAND_DEBUG', env)

    def test_wrong_case_backend_missing_binary_or_hash_rejects_before_launch(self):
        expected = hashlib.sha256(SOURCE.read_bytes()).hexdigest()
        config = p.Configuration(expected)
        valid = dict(suite='lifecycle', case='assessment-quit', backend='wayland', binary=str(SOURCE))
        config.validate(SimpleNamespace(**valid))
        for changes in (dict(case=None), dict(backend='x11'), dict(binary=None), dict(suite='guard')):
            with self.subTest(changes=changes), self.assertRaises(AssertionError):
                config.validate(SimpleNamespace(**dict(valid, **changes)))
        with self.assertRaises(AssertionError):
            p.Configuration('0' * 64).validate(SimpleNamespace(**valid))


if __name__ == '__main__':
    if len(sys.argv) == 3 and sys.argv[1] == '--control':
        print(json.dumps(control(sys.argv[2]), sort_keys=True))
    else:
        unittest.main(verbosity=2)
