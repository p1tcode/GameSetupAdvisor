"""Display/bus-free contracts for the native driver's observation boundary.

Run: python3 -B -m unittest discover -s tests -p test_desktop_driver.py -v
No GI initialization or native application launch is performed here.
"""
from contextlib import ExitStack, redirect_stdout
import importlib.util
import io
import os
import signal
import struct
from pathlib import Path
import unittest
from unittest.mock import Mock, patch


SOURCE = Path(__file__).resolve().parents[1] / 'scripts/check_desktop.py'
SPEC = importlib.util.spec_from_file_location('desktop_driver', SOURCE)
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)
PID = 1234
SECRET = '/invented/private/SYNTHETIC_SECRET_DO_NOT_EXPORT'


class Accessible:
    def __init__(self, name='Public Ω', description='Public description', *,
                 children=(), pid=PID, count=None):
        self.name = name
        self.description = description
        self.children = list(children)
        self.pid = pid
        self.count = len(children) if count is None else count
        self.value_reads = 0

    def clear_cache(self):
        pass

    def get_process_id(self):
        return self.pid

    def get_name(self):
        self.value_reads += 1
        return self.name

    def get_description(self):
        self.value_reads += 1
        return self.description

    def get_role(self):
        return 'synthetic-role'

    def get_child_count(self):
        return self.count

    def get_child_at_index(self, index):
        child = self.children[index]
        if isinstance(child, Exception):
            raise child
        return child


def observer_for(*desktops):
    # Avoid Observer.__init__: these contracts must never initialize host AT-SPI.
    observer = driver.Observer.__new__(driver.Observer)
    observer.pid = PID
    observer.counts = dict(nodes=0, names=0, descriptions=0,
                           nonempty_names=0, nonempty_descriptions=0)
    observer.api = Mock()
    if len(desktops) == 1:
        observer.api.get_desktop.return_value = desktops[0]
    else:
        observer.api.get_desktop.side_effect = desktops
    return observer


class SnapshotContracts(unittest.TestCase):
    def setUp(self):
        self.now = 0.0
        self.sleeps = []
        stack = self.enterContext(ExitStack())
        stack.enter_context(patch.object(driver.time, 'monotonic', lambda: self.now))
        stack.enter_context(patch.object(driver.time, 'sleep', self.advance))

    def advance(self, seconds):
        self.sleeps.append(seconds)
        self.now += seconds

    def test_complete_empty_singleton_and_multiple_trees(self):
        for size in (0, 1, 2):
            with self.subTest(size=size):
                nodes = [Accessible(name=f'Public Ω {i}') for i in range(size)]
                observer = observer_for(Accessible(children=nodes))
                rows = observer.snapshot(1.0)
                self.assertEqual({row[0] for row in rows}, set(nodes))
                self.assertEqual(observer.counts, dict.fromkeys(observer.counts, size))
                self.assertEqual(observer.api.get_desktop.call_count, 1)
                self.assertFalse(self.sleeps)

    def test_missing_child_discards_even_already_matching_partial_rows(self):
        stale_match = Accessible(name='Required state')
        incomplete = Accessible(name='Stale root', children=[None, stale_match])
        current = Accessible(name='Current root', children=[Accessible(name='Current child')])
        observer = observer_for(Accessible(children=[incomplete]), Accessible(children=[current]))
        rows = observer.snapshot(1.0)
        self.assertEqual([name for _, name, _, _ in rows], ['Current root', 'Current child'])
        self.assertEqual(stale_match.value_reads, 2)  # matched before the hole was found
        self.assertEqual(observer.api.get_desktop.call_count, 2)
        self.assertEqual(self.sleeps, [0.05])

    def test_missing_application_root_requires_a_new_complete_sample(self):
        current = Accessible()
        observer = observer_for(Accessible(children=[None]), Accessible(children=[current]))
        self.assertEqual(observer.snapshot(1.0), [(current, current.name, current.description, 'synthetic-role')])
        self.assertEqual(observer.api.get_desktop.call_count, 2)

    def test_persistent_absence_fails_at_original_deadline_not_partial_success(self):
        for desktop in (Accessible(children=[None]), Accessible(children=[Accessible(children=[None])])):
            with self.subTest(root_absent=desktop.children == [None]):
                self.now = 0.0
                observer = observer_for(desktop)
                with self.assertRaisesRegex(AssertionError, 'Accessibility observation deadline exceeded'):
                    observer.snapshot(0.1)
                self.assertEqual(observer.api.get_desktop.call_count, 2)
                self.assertAlmostEqual(self.now, 0.1)

    def test_incomplete_snapshots_never_reach_even_a_vacuously_true_predicate(self):
        observer = observer_for(Accessible(children=[None]))
        predicate = Mock(return_value=True)
        with patch.object(driver, 'STATE_SECONDS', 0.1):
            with self.assertRaisesRegex(AssertionError, 'Accessibility observation deadline exceeded'):
                observer.wait(predicate, 'synthetic state')
        predicate.assert_not_called()

    def test_wait_still_requires_positive_state_after_complete_sample(self):
        observer = observer_for(Accessible(children=[Accessible(name='Wrong state')]))
        with patch.object(driver, 'STATE_SECONDS', 0.1):
            with self.assertRaisesRegex(AssertionError, 'Required native state absent: synthetic state'):
                observer.wait(lambda rows: any(name == 'Required state' for _, name, _, _ in rows),
                              'synthetic state')

    def test_missing_desktop_fails_closed_without_resampling(self):
        observer = observer_for(None)
        with self.assertRaisesRegex(AssertionError, 'Private accessibility desktop unavailable'):
            observer.snapshot(1.0)
        self.assertEqual(observer.api.get_desktop.call_count, 1)
        self.assertFalse(self.sleeps)

    def test_raised_api_errors_are_not_swallowed_or_resampled(self):
        for error in (RuntimeError(SECRET), AttributeError(SECRET)):
            with self.subTest(kind=type(error).__name__):
                observer = observer_for(Accessible(children=[Accessible(children=[error])]))
                with self.assertRaises(type(error)) as raised:
                    observer.snapshot(1.0)
                self.assertIs(raised.exception, error)
                self.assertEqual(observer.api.get_desktop.call_count, 1)
                self.assertFalse(self.sleeps)

    def test_foreign_roots_and_children_rejected_before_value_reads(self):
        for at_root in (True, False):
            with self.subTest(at_root=at_root):
                foreign = Accessible(name=SECRET, pid=PID + 1)
                root = foreign if at_root else Accessible(children=[foreign])
                observer = observer_for(Accessible(children=[root]))
                with self.assertRaisesRegex(AssertionError, 'Unexpected application|Unowned accessible node'):
                    observer.snapshot(1.0)
                self.assertEqual(foreign.value_reads, 0)

    def test_resampling_does_not_bypass_foreign_pid_or_privacy_checks(self):
        for node in (Accessible(pid=PID + 1), Accessible(name=SECRET), Accessible(description=SECRET)):
            with self.subTest(pid=node.pid, private_name=node.name == SECRET):
                observer = observer_for(Accessible(children=[None]), Accessible(children=[node]))
                with self.assertRaises(AssertionError):
                    observer.snapshot(1.0)
                self.assertEqual(observer.api.get_desktop.call_count, 2)

    def test_invalid_accessible_values_fail_instead_of_counting_as_reads(self):
        for values in ((None, 'description'), ('name', None)):
            with self.subTest(values=values):
                observer = observer_for(Accessible(children=[Accessible(*values)]))
                with self.assertRaisesRegex(AssertionError, 'Missing accessible value reads'):
                    observer.snapshot(1.0)
                self.assertEqual(observer.counts['names'], 0)

    def test_root_count_bounds_include_zero_and_max_but_not_negative_or_overflow(self):
        with patch.object(driver, 'MAX_NODES', 3):
            for count in (-1, 0, 1, 3, 4):
                with self.subTest(count=count):
                    observer = observer_for(Accessible(children=[Accessible() for _ in range(max(count, 0))], count=count))
                    if 0 <= count <= 3:
                        self.assertEqual(len(observer.snapshot(1.0)), count)
                    else:
                        with self.assertRaisesRegex(AssertionError, 'Private accessibility root bound exceeded'):
                            observer.snapshot(1.0)

    def test_child_and_total_node_bounds_remain_enforced(self):
        with patch.object(driver, 'MAX_NODES', 3):
            for count in (-1, 0, 1, 2, 3):
                with self.subTest(count=count):
                    root = Accessible(children=[Accessible() for _ in range(max(count, 0))], count=count)
                    observer = observer_for(Accessible(children=[root]))
                    if 0 <= count <= 2:
                        self.assertEqual(len(observer.snapshot(1.0)), count + 1)
                    else:
                        with self.assertRaisesRegex(AssertionError, 'Accessibility child bound exceeded'):
                            observer.snapshot(1.0)
            roots = [Accessible(), Accessible(children=[Accessible(), Accessible()])]
            with self.assertRaisesRegex(AssertionError, 'Accessibility node bound exceeded'):
                observer_for(Accessible(children=roots)).snapshot(1.0)

    def test_cycles_are_visited_once(self):
        root = Accessible()
        child = Accessible(children=[root])
        root.children, root.count = [child], 1
        rows = observer_for(Accessible(children=[root])).snapshot(1.0)
        self.assertEqual([node for node, *_ in rows], [root, child])

    def test_expired_deadline_fails_before_any_api_call(self):
        observer = observer_for(Accessible())
        with self.assertRaisesRegex(AssertionError, 'Accessibility observation deadline exceeded'):
            observer.snapshot(0.0)
        observer.api.get_desktop.assert_not_called()


class DiagnosticContracts(unittest.TestCase):
    def internal_failure(self, error):
        output = io.StringIO()
        with patch.object(driver, 'observe', side_effect=error), redirect_stdout(output):
            with patch.object(driver.sys, 'argv', ['check_desktop.py', '--suite', 'tracer', '--internal', 'observer']):
                self.assertEqual(driver.main(), 1)
        return output.getvalue().strip()

    def test_internal_errors_include_numeric_driver_location_not_payload(self):
        for error in (AttributeError(SECRET), AssertionError(SECRET), OSError(SECRET)):
            with self.subTest(kind=type(error).__name__):
                message = self.internal_failure(error)
                self.assertRegex(message, rf'^GSA_TEST_FAILURE={type(error).__name__};driver_lines=[0-9]+$')
                self.assertNotIn(SECRET, message)
                self.assertNotIn(str(SOURCE.parent), message)
                self.assertEqual(driver.safe_diagnostics('private bus noise\n' + message), message)

    def test_untrusted_exception_type_name_is_not_exported(self):
        error_type = type('SYNTHETIC_SECRET_DO_NOT_EXPORT', (Exception,), {})
        message = self.internal_failure(error_type(SECRET))
        self.assertRegex(message, r'^GSA_TEST_FAILURE=Exception;driver_lines=[0-9]+$')

    def test_trace_is_bounded_and_foreign_frames_are_omitted(self):
        namespace = {}
        # Synthetic stack, no native calls. Only numeric locations from this file
        # are eligible; names/paths/locals must never reach the parent process.
        exec(compile('def recurse(n):\n if n: return recurse(n-1)\n raise ValueError("private")\n',
                     str(SOURCE), 'exec'), namespace)
        try:
            namespace['recurse'](20)
        except ValueError as error:
            message = driver.failure_diagnostic(error)
        self.assertEqual(message, 'GSA_TEST_FAILURE=ValueError;driver_lines=2,2,2,2,2,3')
        self.assertNotIn('recurse', message)
        self.assertNotIn('private', message)

    def test_payloads_spoofed_records_and_unbounded_diagnostics_are_rejected(self):
        good = 'GSA_TEST_FAILURE=AttributeError;driver_lines=1,2,3'
        for bad in (f'GSA_TEST_FAILURE={SECRET}', good + SECRET,
                    'GSA_TEST_FAILURE=AttributeError;driver_lines=' + ','.join(['1'] * 7),
                    'GSA_TEST_FAILURE=AttributeError;driver_lines=1234567'):
            with self.subTest(bad=bad):
                self.assertEqual(driver.safe_diagnostics(bad), 'no accepted evidence')
        self.assertEqual(driver.safe_diagnostics('\n'.join([good] * 100)), '; '.join([good] * 4))


class LifecycleContracts(unittest.TestCase):
    def test_all_production_suites_resolve_the_real_binary_not_a_widget_harness(self):
        for suite in ('tracer', 'lifecycle', 'guard'):
            with self.subTest(suite=suite), patch.object(driver, 'cargo_artifact', return_value=SOURCE) as build:
                self.assertEqual(driver.resolve_binary(None, suite), SOURCE)
                build.assert_called_once_with('gsadvisor-desktop', 'bin')

    def test_inotify_overflow_and_unowned_events_cannot_pass_as_no_reads(self):
        watch = driver.ReadWatch.__new__(driver.ReadWatch)
        watch.fd, watch.watches = 1234, {1: 'owned-synthetic-file'}
        for wd, mask, expected in [(1, 0x20, True), (1, 0x800, False), (-1, 0x4000, None), (2, 0x20, None)]:
            with self.subTest(wd=wd, mask=mask), patch.object(driver.os, 'read', return_value=struct.pack('iIII', wd, mask, 0, 0)):
                if expected is None:
                    with self.assertRaises(AssertionError):
                        watch.opened()
                else:
                    self.assertEqual(watch.opened(), expected)

    def test_pid_reuse_or_dead_worker_is_never_signalled(self):
        worker = driver.OwnedWorker.__new__(driver.OwnedWorker)
        worker.pid, worker.fd, worker.identity = 1234, 5678, {'start': 10}
        for current in (None, {'start': 11, 'state': b'S'}, {'start': 10, 'state': b'Z'}):
            with self.subTest(current=current), patch.object(driver, 'process_identity', return_value=current), \
                    patch.object(driver.signal, 'pidfd_send_signal') as send:
                with self.assertRaises(AssertionError):
                    worker.send(signal.SIGSTOP)
                send.assert_not_called()
        with patch.object(driver, 'process_identity', return_value={'start': 10, 'state': b'T'}), \
                patch.object(driver.signal, 'pidfd_send_signal') as send:
            worker.send(signal.SIGKILL)
            send.assert_called_once_with(5678, signal.SIGKILL)

    def test_button_presence_never_activates_an_insensitive_control(self):
        node = Mock()
        node.get_state_set.return_value.contains.return_value = False
        observer = Mock()
        observer.api.Role.PUSH_BUTTON = 'button'
        def wait(predicate, label):
            self.assertFalse(predicate([(node, 'Assess', '', 'button')]))
            node.get_state_set.return_value.contains.return_value = True
            self.assertTrue(predicate([(node, 'Assess', '', 'button')]))
            return []
        observer.wait.side_effect = wait
        driver.button_rows(observer, 'Assess')


if __name__ == '__main__':
    unittest.main(verbosity=2)
