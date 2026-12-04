"""Display/bus-free contracts for the native driver's observation boundary.

Run: python3 -B -m unittest discover -s tests -p test_desktop_driver.py -v
No GI initialization or native application launch is performed here.
"""
from contextlib import ExitStack, contextmanager, redirect_stdout, redirect_stderr
import importlib.util
import io
import json
import os
import signal
import socket
import struct
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch


SOURCE = Path(__file__).resolve().parents[1] / 'scripts/check_desktop.py'
SPEC = importlib.util.spec_from_file_location('desktop_driver', SOURCE)
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)
PID = 1234
SECRET = '/invented/private/SYNTHETIC_SECRET_DO_NOT_EXPORT'


class AccessibleApiError(Exception):
    """Stand-in for GLib.Error; contracts never initialize GI."""


class Accessible:
    def __init__(self, name='Public Ω', description='Public description', *,
                 children=(), pid=PID, count=None, defunct=False):
        self.name = name
        self.description = description
        self.children = list(children)
        self.pid = pid
        self.count = len(children) if count is None else count
        self.value_reads = 0
        self.defunct = defunct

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

    def get_state_set(self):
        return SimpleNamespace(contains=lambda _: self.defunct)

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
    observer.api_error = AccessibleApiError
    observer.counts = dict(nodes=0, names=0, descriptions=0,
                           nonempty_names=0, nonempty_descriptions=0)
    observer.api = Mock()
    if len(desktops) == 1:
        observer.api.get_desktop.return_value = desktops[0]
    else:
        observer.api.get_desktop.side_effect = desktops
    return observer


class KeyboardReadinessContracts(unittest.TestCase):
    def rows(self, summary='No matching recommendation'):
        rows = [
            (Mock(), 'Partial result', '', 'label'),
            (Mock(), driver.TITLE, '', 'grouping'),
            (Mock(), driver.TITLE, '', 'label'),
        ]
        node = Mock()
        node.get_attributes.return_value = {'level': '2'}
        rows.append((node, summary, '', 'heading'))
        return rows

    def recommended_rows(self):
        rec = Mock()
        rec.get_attributes.return_value = {'level': '3'}
        detail = Mock()
        detail.get_attributes.return_value = {'level': '2'}
        return [
            (Mock(), 'Partial result', '', 'label'),
            (Mock(), driver.TITLE, '', 'grouping'),
            (Mock(), driver.TITLE, '', 'label'),
            (rec, 'RECOMMENDED CHANGES (2)', '', 'heading'),
            (detail, 'Enable kernel NTSync synchronization', '', 'heading'),
        ]

    def overlap_rows(self, *, with_recommended=False):
        overlap = Mock()
        overlap.get_attributes.return_value = {'level': '3'}
        detail = Mock()
        detail.get_attributes.return_value = {'level': '2'}
        rows = [
            (Mock(), 'Partial result', '', 'label'),
            (Mock(), driver.TITLE, '', 'grouping'),
            (Mock(), driver.TITLE, '', 'label'),
        ]
        if with_recommended:
            rec = Mock()
            rec.get_attributes.return_value = {'level': '3'}
            rows.append((rec, 'RECOMMENDED CHANGES (2)', '', 'heading'))
        rows.extend([
            (overlap, 'Overlapping settings', '', 'heading'),
            (detail, 'Conflicting DXVK override', '', 'heading'),
        ])
        return rows

    def observer(self):
        return SimpleNamespace(
            api=SimpleNamespace(Role=SimpleNamespace(HEADING='heading', GROUPING='grouping', LABEL='label'))
        )

    def test_requires_status_and_every_exact_semantic_heading_in_one_sample(self):
        for summary in ('No matching recommendation', 'Already good · 2 settings'):
            with self.subTest(summary=summary):
                rows = self.rows(summary)
                self.assertTrue(driver.keyboard_assessment_ready(self.observer(), rows))
                for index in range(len(rows)):
                    self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows[:index] + rows[index + 1:]))
                self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows + [rows[1]]))
                self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows + [rows[3]]))
                node, name, description, _ = rows[1]
                rows[1] = node, name, description, 'label'
                self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows))

    def test_recommended_changes_split_pane_headings_require_exact_levels(self):
        rows = self.recommended_rows()
        self.assertTrue(driver.keyboard_assessment_ready(self.observer(), rows))
        for index in range(len(rows)):
            self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows[:index] + rows[index + 1:]))
        self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows + [rows[3]]))
        self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows + [rows[4]]))
        rows[3][0].get_attributes.return_value = {'level': '2'}
        self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows))
        rows[3][0].get_attributes.return_value = {'level': '3'}
        rows[4][0].get_attributes.return_value = {'level': '3'}
        self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows))

    def test_overlap_only_and_combined_headings_require_exact_levels(self):
        for with_recommended in (False, True):
            with self.subTest(with_recommended=with_recommended):
                rows = self.overlap_rows(with_recommended=with_recommended)
                self.assertTrue(driver.keyboard_assessment_ready(self.observer(), rows))
                for index in range(len(rows)):
                    reduced = rows[:index] + rows[index + 1:]
                    if with_recommended and index in (3, 4):
                        self.assertTrue(driver.keyboard_assessment_ready(self.observer(), reduced))
                    else:
                        self.assertFalse(driver.keyboard_assessment_ready(self.observer(), reduced))
                if with_recommended:
                    self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows[:3] + rows[5:]))
                self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows + [rows[-2]]))
                self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows + [rows[-1]]))
                rows[-2][0].get_attributes.return_value = {'level': '2'}
                self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows))
                rows[-2][0].get_attributes.return_value = {'level': '3'}
                rows[-1][0].get_attributes.return_value = {'level': '3'}
                self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows))
                if with_recommended:
                    rows[3][0].get_attributes.return_value = {'level': '2'}
                    rows[-1][0].get_attributes.return_value = {'level': '2'}
                    self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows))

    def test_rejects_contradictory_and_stale_ready_to_assess_headings(self):
        empty = self.rows()
        rec = self.recommended_rows()
        overlap = self.overlap_rows()
        self.assertFalse(driver.keyboard_assessment_ready(self.observer(), empty + rec[3:]))
        self.assertFalse(driver.keyboard_assessment_ready(self.observer(), empty + overlap[3:]))
        self.assertFalse(driver.keyboard_assessment_ready(self.observer(), empty + [rec[4]]))
        stale_heading = Mock()
        stale_heading.get_attributes.return_value = {'level': '2'}
        for base in (empty, rec, overlap):
            self.assertFalse(driver.keyboard_assessment_ready(self.observer(), base + [(stale_heading, 'Ready to assess', '', 'heading')]))
            self.assertFalse(driver.keyboard_assessment_ready(self.observer(), base + [(Mock(), 'Ready to assess', '', 'label')]))

    def test_wrong_level_waits_but_attribute_api_failure_propagates(self):
        rows = self.rows()
        rows[3][0].get_attributes.return_value = {'level': '3'}
        self.assertFalse(driver.keyboard_assessment_ready(self.observer(), rows))
        rows[3][0].get_attributes.side_effect = AccessibleApiError('not suppressed')
        with self.assertRaises(AccessibleApiError):
            driver.keyboard_assessment_ready(self.observer(), rows)

        rec_rows = self.recommended_rows()
        rec_rows[4][0].get_attributes.side_effect = AccessibleApiError('not suppressed')
        with self.assertRaises(AccessibleApiError):
            driver.keyboard_assessment_ready(self.observer(), rec_rows)

        ov_rows = self.overlap_rows()
        ov_rows[3][0].get_attributes.side_effect = AccessibleApiError('not suppressed')
        with self.assertRaises(AccessibleApiError):
            driver.keyboard_assessment_ready(self.observer(), ov_rows)

    def test_persistent_status_only_sample_expires_with_the_original_wait_budget(self):
        rows = self.rows()[:1]
        now = [0.0]
        observer = driver.Observer.__new__(driver.Observer)
        observer.api = self.observer().api
        observer.snapshot = Mock(return_value=rows)
        with patch.object(driver.time, 'monotonic', lambda: now[0]), \
             patch.object(driver.time, 'sleep', lambda seconds: now.__setitem__(0, now[0] + seconds)), \
             patch.object(driver, 'STATE_SECONDS', .1):
            with self.assertRaisesRegex(AssertionError, 'Required native state absent'):
                observer.wait(lambda sample: driver.keyboard_assessment_ready(observer, sample), 'keyboard assessment')
        self.assertAlmostEqual(now[0], .1)
        self.assertEqual(observer.snapshot.call_count, 2)
        for call in observer.snapshot.call_args_list:
            self.assertEqual(call.args, (.1,))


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

    def test_required_positive_timeout_is_unavailable_but_api_errors_still_fail(self):
        observer = observer_for(Accessible(children=[Accessible(name='Wrong state')]))
        with patch.object(driver, 'STATE_SECONDS', 0.1), self.assertRaises(driver.RequiredUnavailable):
            observer.wait(lambda rows: False, 'active discovery', required_positive=True)
        error = RuntimeError(SECRET)
        observer = observer_for(Accessible(children=[Accessible(children=[error])]))
        with self.assertRaises(RuntimeError) as raised:
            observer.wait(lambda rows: False, 'active discovery', required_positive=True)
        self.assertIs(raised.exception, error)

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

    def test_confirmed_destroyed_owned_widget_discards_whole_sample(self):
        destroyed = Accessible()
        destroyed.get_name = Mock(side_effect=AccessibleApiError(SECRET))
        destroyed.get_state_set = Mock()
        destroyed.get_state_set.return_value.contains.side_effect = [False, True]
        matched = Accessible(name='Old matching state')
        old = Accessible(children=[destroyed, matched])
        current = Accessible(name='Current state')
        observer = observer_for(Accessible(children=[old]), Accessible(children=[current]))
        rows = observer.snapshot(1.0)
        self.assertEqual([name for _, name, _, _ in rows], ['Current state'])
        self.assertEqual(matched.value_reads, 2)
        self.assertEqual(observer.api.get_desktop.call_count, 2)
        self.assertEqual(destroyed.get_state_set.return_value.contains.call_count, 2)
        destroyed.get_state_set.return_value.contains.assert_called_with(observer.api.StateType.DEFUNCT)

    def test_negative_child_count_requires_confirmed_destroyed_state(self):
        destroyed = Accessible(count=-1)
        destroyed.get_state_set = Mock()
        destroyed.get_state_set.return_value.contains.side_effect = [False, True]
        current = Accessible(name='Current state')
        observer = observer_for(Accessible(children=[destroyed]), Accessible(children=[current]))
        self.assertEqual([name for _, name, _, _ in observer.snapshot(1.0)], ['Current state'])
        self.assertEqual(observer.api.get_desktop.call_count, 2)

    def test_unknown_or_failed_destroyed_state_keeps_api_error_fatal(self):
        for state in (False, None, AccessibleApiError(SECRET)):
            with self.subTest(state=state):
                node = Accessible()
                error = AccessibleApiError(SECRET)
                node.get_name = Mock(side_effect=error)
                node.get_state_set = Mock()
                if state is None:
                    node.get_state_set.return_value = None
                elif isinstance(state, Exception):
                    node.get_state_set.side_effect = state
                else:
                    node.get_state_set.return_value.contains.return_value = state
                observer = observer_for(Accessible(children=[node]))
                with self.assertRaises(AccessibleApiError):
                    observer.snapshot(1.0)
                self.assertEqual(observer.api.get_desktop.call_count, 1)
                self.assertFalse(self.sleeps)

    def test_persistently_destroyed_widget_never_reaches_predicate_or_extends_deadline(self):
        node = Accessible()
        node.get_name = Mock(side_effect=AccessibleApiError(SECRET))
        node.get_state_set = Mock()
        node.get_state_set.return_value.contains.return_value = True
        observer = observer_for(Accessible(children=[node]))
        predicate = Mock(return_value=True)
        with patch.object(driver, 'STATE_SECONDS', 0.1), self.assertRaisesRegex(
                AssertionError, 'Accessibility observation deadline exceeded'):
            observer.wait(predicate, 'synthetic state')
        predicate.assert_not_called()
        self.assertAlmostEqual(self.now, 0.1)

    def test_foreign_roots_and_children_rejected_before_value_reads(self):
        for at_root in (True, False):
            with self.subTest(at_root=at_root):
                foreign = Accessible(name=SECRET, pid=PID + 1, defunct=True)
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

    def test_typed_glib_details_export_only_allowlisted_domain_and_bounded_code(self):
        class Error(Exception):
            def __init__(self, domain, code):
                super().__init__(SECRET)
                self.domain, self.code = domain, code
        with patch.dict(driver.sys.modules, {'gi.repository.GLib': SimpleNamespace(Error=Error)}):
            for domain, code, expected in [('atspi_error', 1, 'atspi_error;code=1'),
                                            (SECRET, 70000, 'other;code=65535')]:
                message = self.internal_failure(Error(domain, code))
                self.assertIn(';domain=' + expected, message)
                self.assertNotIn(SECRET, message)
                self.assertEqual(driver.safe_diagnostics(message), message)
        self.assertEqual(driver.safe_diagnostics(
            'GSA_TEST_FAILURE=GLibError;driver_lines=1;domain=' + SECRET + ';code=1'),
            'no accepted evidence')


class ConfirmationTelemetryContracts(unittest.TestCase):
    setUp = SnapshotContracts.setUp
    advance = SnapshotContracts.advance

    def traced(self, *desktops):
        observer = observer_for(*desktops)
        observer.api.Role.PUSH_BUTTON = 'button'
        observer.api.Role.FRAME = 'frame'
        observer.confirmation_trace = driver.ConfirmationTrace()
        return observer, observer.confirmation_trace

    def test_flags_are_allowlisted_and_do_not_query_unrelated_actions(self):
        observer, trace = self.traced(None)
        unrelated = Accessible(name=SECRET)
        unrelated.get_action_iface = Mock(side_effect=AssertionError('unrelated action'))
        trace.begin()
        trace.node(observer.api, unrelated, SECRET, 'label')
        trace.node(observer.api, Accessible(), 'Quit during assessment?', 'alert')
        trace.node(observer.api, Accessible(), 'Keep assessing', 'label')
        button = Mock()
        button.get_action_iface.return_value.get_n_actions.return_value = 1
        button.get_action_iface.return_value.get_action_name.return_value = 'click'
        button.get_state_set.return_value.contains.return_value = True
        trace.node(observer.api, button, 'Quit application', 'button')
        trace.end('complete')
        record = trace.record()
        self.assertTrue(record['complete_flags']['assessment_heading'])
        self.assertTrue(record['complete_flags']['assessment_keep_present'])
        self.assertFalse(record['complete_flags']['assessment_keep_button'])
        for suffix in ('present', 'button', 'click', 'sensitive'):
            self.assertTrue(record['complete_flags']['quit_' + suffix])
        unrelated.get_action_iface.assert_not_called()
        self.assertNotIn(SECRET, json.dumps(record))

    def test_incomplete_partial_flags_never_become_complete_or_reach_predicate(self):
        match = Accessible(name='Quit during assessment?')
        observer, trace = self.traced(Accessible(children=[Accessible(children=[None, match])]),
                                      Accessible(children=[Accessible()]))
        rows = observer.snapshot(1)
        self.assertEqual(trace.record()['snapshots'], dict(complete=1, incomplete=1, failed=0))
        self.assertTrue(trace.record()['partial_flags']['assessment_heading'])
        self.assertFalse(trace.record()['complete_flags']['assessment_heading'])
        self.assertFalse(any(row[1] == match.name for row in rows))

    def test_trace_does_not_hide_api_errors_or_privacy_and_ownership_failures(self):
        for node in (Accessible(name=SECRET), Accessible(pid=PID + 1),
                     Accessible(children=[RuntimeError(SECRET)])):
            observer, trace = self.traced(Accessible(children=[node]))
            with self.assertRaises((AssertionError, RuntimeError)):
                observer.snapshot(1)
            self.assertEqual(trace.record()['snapshots'], dict(complete=0, incomplete=0, failed=1))
            self.assertNotIn(SECRET, json.dumps(trace.record()))
            self.assertFalse(self.sleeps)

    def test_original_wait_deadline_and_predicate_are_unchanged(self):
        observer, trace = self.traced(Accessible(children=[Accessible()]))
        predicate = Mock(return_value=False)
        with patch.object(driver, 'STATE_SECONDS', .1), self.assertRaisesRegex(AssertionError, 'Required native state absent'):
            observer.wait(predicate, SECRET)
        self.assertAlmostEqual(self.now, .1)
        self.assertEqual(predicate.call_count, 2)
        self.assertEqual(trace.record()['predicates'], 2)
        self.assertFalse(trace.record()['ready'])
        self.assertNotIn(SECRET, json.dumps(trace.record()))

    def test_timing_buckets_and_transport_have_finite_schema(self):
        for duration, bucket in [(0, 0), (.049, 0), (.05, 1), (.249, 1), (.25, 2), (.999, 2), (1, 3), (15, 3)]:
            _, trace = self.traced(None)
            trace.begin()
            self.advance(duration)
            trace.end('complete')
            record = trace.record()
            self.assertEqual(record['snapshot_buckets'], [int(i == bucket) for i in range(4)])
            line = 'GSA_CONFIRM_TRACE=' + json.dumps(record, sort_keys=True)
            self.assertEqual(driver.safe_confirmation_diagnostics(line), [line])
            for field, bad in [('ready', SECRET), ('predicates', -1), ('extra', SECRET),
                               ('complete_flags', {'assessment_heading': True})]:
                self.assertEqual(driver.safe_confirmation_diagnostics('GSA_CONFIRM_TRACE=' + json.dumps(dict(record, **{field: bad}))), [])
            self.assertEqual(driver.safe_confirmation_diagnostics(line + SECRET), [])

    def test_action_errors_and_bounds_remain_fatal_never_invoke_action(self):
        observer, trace = self.traced(None)
        for count in (-1, 33):
            button = Mock()
            button.get_action_iface.return_value.get_n_actions.return_value = count
            trace.begin()
            with self.assertRaises(AssertionError):
                trace.node(observer.api, button, 'Quit application', 'button')
            button.get_action_iface.return_value.do_action.assert_not_called()
        error = RuntimeError(SECRET)
        button.get_action_iface.side_effect = error
        with self.assertRaises(RuntimeError) as raised:
            trace.node(observer.api, button, 'Quit application', 'button')
        self.assertIs(raised.exception, error)

    def test_action_absence_unknown_names_and_inactive_frames_are_only_flags(self):
        observer, trace = self.traced(None)
        node = Mock()
        node.get_state_set.return_value.contains.return_value = False
        for count in (0, 1, 32):
            trace.begin()
            node.get_action_iface.return_value.get_n_actions.return_value = count
            node.get_action_iface.return_value.get_action_name.return_value = SECRET
            trace.node(observer.api, node, 'Keep assessing', 'button')
            trace.node(observer.api, node, 'GameSetupAdvisor', 'frame')
            trace.end('complete')
            flags = trace.record()['complete_flags']
            self.assertTrue(flags['assessment_keep_button'])
            self.assertFalse(flags['assessment_keep_click'])
            self.assertFalse(flags['assessment_keep_sensitive'])
            self.assertFalse(flags['frame_active'])
            self.assertNotIn(SECRET, json.dumps(trace.record()))
            node.get_action_iface.return_value.do_action.assert_not_called()
        node.get_action_iface.return_value = None
        trace.begin()
        trace.node(observer.api, node, 'Keep assessing', 'button')
        self.assertFalse(trace.flags['assessment_keep_click'])

    def test_snapshot_deadline_is_failed_partial_not_complete_or_predicate_success(self):
        heading = Accessible(name='Quit during assessment?', children=[Accessible()])
        heading.get_name = lambda: (self.advance(driver.STATE_SECONDS), heading.name)[1]
        observer, trace = self.traced(Accessible(children=[heading]))
        predicate = Mock(return_value=True)
        with self.assertRaisesRegex(AssertionError, 'Accessibility observation deadline exceeded'):
            observer.wait(predicate, SECRET)
        predicate.assert_not_called()
        record = trace.record()
        self.assertEqual(record['snapshots'], dict(complete=0, incomplete=0, failed=1))
        self.assertEqual(record['snapshot_buckets'], [0, 0, 0, 1])
        self.assertTrue(record['partial_flags']['assessment_heading'])
        self.assertFalse(record['complete_flags']['assessment_heading'])
        self.assertEqual(self.now, driver.STATE_SECONDS)

    def test_observed_missing_response_sequence_is_fatal_not_focus_or_role_fallback(self):
        parent, dialog = Accessible(), Accessible()
        dialog.get_parent = Mock(return_value=parent)
        heading = [(dialog, 'Quit during assessment?', '', 'alert')]
        responses = [(Accessible(), 'Keep assessing', '', 'button'),
                     (Accessible(), 'Quit application', '', 'button')]
        for rows, passes in [(heading, False), (heading + responses, True),
                             (heading + [(n, name, text, 'label') for n, name, text, _ in responses], False)]:
            self.now = 0.0
            observer = observer_for(None)
            observer.api.Role.PUSH_BUTTON = 'button'
            observer.api.Role.ALERT = 'alert'
            observer.activate = Mock()
            observer.snapshot = Mock(return_value=rows)
            output = io.StringIO()
            with patch.object(driver, 'button_rows', return_value=[(parent, '', '', '')]), \
                    patch.object(driver, 'STATE_SECONDS', .1), redirect_stdout(output):
                if passes:
                    self.assertEqual(driver.confirm(observer), ('Keep assessing', parent, dialog))
                else:
                    with self.assertRaisesRegex(AssertionError, 'Required native state absent'):
                        driver.confirm(observer)
                    self.assertAlmostEqual(self.now, .1)
            observer.activate.assert_called_once()  # original Close only; no focus/action retry
            record = json.loads(driver.safe_confirmation_diagnostics(output.getvalue())[0].split('=', 1)[1])
            self.assertEqual(record['ready'], passes)
            self.assertIsNone(observer.confirmation_trace)


class DismissalContracts(unittest.TestCase):
    setUp = SnapshotContracts.setUp
    advance = SnapshotContracts.advance

    def test_dismissal_observes_positive_removal_without_traversing_transient_or_sibling(self):
        branch, sibling = Accessible(), Accessible()
        parent = Accessible(children=[branch])
        observer = observer_for(None)
        for node in (branch, sibling):
            node.get_child_count = Mock(side_effect=RuntimeError(SECRET))
        parent.get_child_at_index = Mock(side_effect=[branch, sibling])
        observer.wait_removed(parent, branch)
        self.assertEqual(self.sleeps, [0.05])
        observer.api.get_desktop.assert_not_called()
        for node in (branch, sibling):
            node.get_child_count.assert_not_called()
            self.assertEqual(node.value_reads, 0)

    def test_dismissal_holes_never_prove_absence_and_persistent_branch_fails(self):
        branch = Accessible()
        for child in (None, branch):
            parent = Accessible(children=[child])
            observer = observer_for(None)
            self.now = 0.0
            with patch.object(driver, 'STATE_SECONDS', 0.1), self.assertRaises(AssertionError):
                observer.wait_removed(parent, branch)
            self.assertAlmostEqual(self.now, 0.1)
        parent.get_child_at_index = Mock(side_effect=[None, Accessible()])
        observer.wait_removed(parent, branch)
        self.assertEqual(parent.get_child_at_index.call_count, 2)

    def test_dismissal_bounds_ownership_and_api_errors_are_not_unavailability(self):
        observer = observer_for(None)
        branch = Accessible()
        for parent in (Accessible(pid=PID + 1), Accessible(children=[Accessible(pid=PID + 1)]),
                       Accessible(count=-1), Accessible(count=driver.MAX_NODES + 1)):
            with self.subTest(parent=parent), self.assertRaises(AssertionError):
                observer.wait_removed(parent, branch)
        for error in (RuntimeError(SECRET), AttributeError(SECRET)):
            parent = Accessible()
            parent.get_child_count = Mock(side_effect=error)
            with self.assertRaises(type(error)) as raised:
                observer.wait_removed(parent, branch)
            self.assertIs(raised.exception, error)
            parent.get_child_count.assert_called_once()
        observer.wait_removed(Accessible(), branch)  # complete empty parent is removal

    def test_keep_uses_one_native_action_then_the_confirmed_parent_branch(self):
        observer = Mock()
        parent, branch = Accessible(), Accessible()
        with patch.object(driver, 'click') as click:
            driver.keep_working(observer, ('Keep discovering', parent, branch))
        click.assert_called_once_with(observer, 'Keep discovering')
        observer.wait_removed.assert_called_once_with(parent, branch)
        observer.wait.assert_not_called()  # no recursive scan of the dying dialog

    def test_confirmation_waits_for_native_responses_not_just_the_heading(self):
        observer = Mock(pid=PID)
        observer.api.Role.PUSH_BUTTON = 'button'
        observer.api.Role.ALERT = 'alert'
        parent, dialog = Accessible(), Accessible()
        dialog.get_parent = Mock(return_value=parent)
        heading = [(dialog, 'Quit during discovery?', '', 'alert')]
        keep = [(Accessible(), 'Keep discovering', '', 'button')]
        quit_ = [(Accessible(), 'Quit application', '', 'button')]
        complete = heading + keep + quit_
        def wait(predicate, label):
            self.assertFalse(predicate(heading))
            self.assertFalse(predicate(heading + keep))
            self.assertFalse(predicate(heading + quit_))
            self.assertFalse(predicate(heading + [(Accessible(), 'Keep discovering', '', 'label')] + quit_))
            self.assertTrue(predicate(complete))
            return complete
        observer.wait.side_effect = wait
        with patch.object(driver, 'button_rows', return_value=[(parent, '', '', '')]):
            self.assertEqual(driver.confirm(observer, discovery=True), ('Keep discovering', parent, dialog))
            with self.assertRaisesRegex(AssertionError, 'actual active operation'):
                driver.confirm(observer, discovery=False)


class DetailsDismissalContracts(unittest.TestCase):
    def test_waits_for_departing_branch_before_reading_the_report(self):
        observer = Mock(pid=PID)
        observer.api.Role.PUSH_BUTTON = 'button'
        parent, branch, button = Accessible(), Accessible(), Accessible()
        branch.get_parent = Mock(return_value=parent)
        button.get_parent = Mock(return_value=branch)
        before = [(parent, 'Report', '', 'panel')]
        opened = [(button, 'Close details', '', 'button')]
        order = []
        def activate(*args):
            order.append('click')
            branch.get_parent.side_effect = AssertionError('Reading a closing dialog')
            button.get_parent.side_effect = AssertionError('Reading a disposed child')
        observer.activate.side_effect = activate
        observer.wait_removed.side_effect = lambda *args: order.append('removed')
        def wait(predicate, label):
            self.assertEqual(order, ['click', 'removed'])
            self.assertTrue(predicate([(parent, 'Appearance', '', 'button')]))
            return before
        observer.wait.side_effect = wait
        self.assertIs(driver.dismiss_details(observer, before, opened), before)
        observer.wait_removed.assert_called_once_with(parent, branch)
        observer.activate.assert_called_once_with(opened, 'Close details', ('button',))

    def test_unowned_parent_is_rejected_before_action(self):
        observer = Mock(pid=PID)
        observer.api.Role.PUSH_BUTTON = 'button'
        button = Accessible()
        button.get_parent = Mock(return_value=Accessible(pid=PID + 1))
        with self.assertRaisesRegex(AssertionError, 'no owned ancestor'):
            driver.dismiss_details(observer, [], [(button, 'Close details', '', 'button')])
        observer.activate.assert_not_called()


class RefreshContracts(unittest.TestCase):
    setUp = SnapshotContracts.setUp
    advance = SnapshotContracts.advance

    def setup_refresh(self):
        observer = Mock(pid=PID)
        observer.api.Role.PUSH_BUTTON = 'button'
        observer.api.StateType.SENSITIVE = 'sensitive'
        generation, parent, refresh = Accessible(), Accessible(), Accessible()
        generation.get_parent = Mock(return_value=parent)
        refresh.get_state_set = Mock()
        refresh.get_state_set.return_value.contains.return_value = True
        before = [(parent, '', '', 'panel'), (generation, 'Discovery result 1', '', 'label'),
                  (refresh, 'Refresh library', '', 'button')]
        after = [(Accessible(), 'Discovery result 2', '', 'label')]
        observer.snapshot.return_value = after
        return observer, generation, parent, refresh, before, after

    def test_refresh_waits_for_removal_and_native_completion_before_any_recursive_read(self):
        observer, generation, parent, refresh, before, after = self.setup_refresh()
        order = []
        observer.activate.side_effect = lambda *args: order.append('activate')
        def removed(actual_parent, actual_branch, *, deadline):
            self.assertIs(actual_parent, parent)
            self.assertIs(actual_branch, generation)
            self.assertEqual(deadline, driver.STATE_SECONDS)
            order.append('removed')
        observer.wait_removed.side_effect = removed
        observer.wait.side_effect = AssertionError('Recursive traversal during disposable coverage replacement')
        refresh.get_state_set.return_value.contains.side_effect = [False, True]
        def snapshot(deadline):
            self.assertEqual(order, ['activate', 'removed'])
            self.assertEqual(self.sleeps, [0.05])
            self.assertEqual(deadline, driver.STATE_SECONDS)
            return after
        observer.snapshot.side_effect = snapshot
        self.assertIs(driver.refresh_library(observer, before, {'Discovery result 1'}), after)
        observer.activate.assert_called_once_with(before, 'Refresh library', ('button',))
        observer.wait_removed.assert_called_once()
        observer.snapshot.assert_called_once()
        observer.wait.assert_not_called()
        self.assertEqual(generation.value_reads, 0)  # Never query the disposed child again.

    def test_refresh_requires_one_new_completed_generation_not_previous_or_partial_rows(self):
        observer, _, _, _, before, after = self.setup_refresh()
        for names in ([], ['Discovery result 1'], ['Discovery result 1 · Previous discovery'],
                      ['Discovery result 2 · Previous discovery'], ['Discovery result invalid'],
                      ['Discovery result 2', 'Discovery result 3']):
            with self.subTest(names=names):
                self.now = 0.0
                partial = [(Accessible(), name, '', 'label') for name in names]
                observer.snapshot.side_effect = [partial, after]
                self.assertIs(driver.refresh_library(observer, before, {'Discovery result 1'}), after)
                self.assertAlmostEqual(self.now, 0.05)

    def test_busy_refresh_never_traverses_and_does_not_restart_the_removal_deadline(self):
        observer, _, _, refresh, before, _ = self.setup_refresh()
        refresh.get_state_set.return_value.contains.return_value = False
        observer.wait_removed.side_effect = lambda *args, **kw: self.advance(0.05)
        with patch.object(driver, 'STATE_SECONDS', 0.1), self.assertRaisesRegex(AssertionError, 'deadline'):
            driver.refresh_library(observer, before, {'Discovery result 1'})
        self.assertAlmostEqual(self.now, 0.1)
        observer.snapshot.assert_not_called()
        observer.activate.assert_called_once()

    def test_persistent_old_generation_is_failure_not_vacuous_refresh_success(self):
        observer, _, _, _, before, _ = self.setup_refresh()
        observer.snapshot.return_value = before
        with patch.object(driver, 'STATE_SECONDS', 0.1), self.assertRaisesRegex(AssertionError, 'deadline'):
            driver.refresh_library(observer, before, {'Discovery result 1'})
        self.assertEqual(observer.snapshot.call_count, 2)
        self.assertAlmostEqual(self.now, 0.1)

    def test_missing_ambiguous_and_foreign_baselines_fail_before_action(self):
        for change in ('empty', 'no-generation', 'no-control', 'two-generations', 'two-controls',
                       'foreign-generation', 'foreign-control', 'foreign-parent', 'missing-parent',
                       'unknown-parent'):
            with self.subTest(change=change):
                observer, generation, parent, refresh, before, _ = self.setup_refresh()
                if change == 'empty':
                    before = []
                elif change == 'no-generation':
                    before = [row for row in before if row[0] is not generation]
                elif change == 'no-control':
                    before = [row for row in before if row[0] is not refresh]
                elif change == 'two-generations':
                    before += [before[1]]
                elif change == 'two-controls':
                    before += [before[2]]
                elif change == 'missing-parent':
                    generation.get_parent.return_value = None
                elif change == 'unknown-parent':
                    generation.get_parent.return_value = Accessible()
                else:
                    {'foreign-generation': generation, 'foreign-control': refresh,
                     'foreign-parent': parent}[change].pid = PID + 1
                with self.assertRaises(AssertionError):
                    driver.refresh_library(observer, before, {'Discovery result 1'})
                observer.activate.assert_not_called()
                observer.snapshot.assert_not_called()

    def test_api_errors_at_removal_state_or_fresh_snapshot_stay_fatal_without_retries(self):
        for location in ('removal', 'state', 'snapshot'):
            for error in (RuntimeError(SECRET), TimeoutError(SECRET), AttributeError(SECRET)):
                with self.subTest(location=location, kind=type(error).__name__):
                    observer, _, _, refresh, before, _ = self.setup_refresh()
                    call = {'removal': observer.wait_removed, 'state': refresh.get_state_set,
                            'snapshot': observer.snapshot}[location]
                    call.side_effect = error
                    with self.assertRaises(type(error)) as raised:
                        driver.refresh_library(observer, before, {'Discovery result 1'})
                    self.assertIs(raised.exception, error)
                    call.assert_called_once()
                    self.assertFalse(self.sleeps)
                    observer.activate.assert_called_once()

    def test_targeted_removal_obeys_supplied_deadline_without_refreshing_its_budget(self):
        branch = Accessible()
        observer = observer_for(None)
        with self.assertRaisesRegex(AssertionError, 'did not leave'):
            observer.wait_removed(Accessible(children=[branch]), branch, deadline=0.1)
        self.assertAlmostEqual(self.now, 0.1)
        parent = Accessible()
        parent.get_child_count = Mock(side_effect=RuntimeError('expired must not query'))
        with self.assertRaises(AssertionError):
            observer.wait_removed(parent, branch, deadline=0.1)
        parent.get_child_count.assert_not_called()


class AccountingContracts(unittest.TestCase):
    def run_main(self, *, suite='lifecycle', case=None, preflight=None, outcomes=None, empty=False):
        output, errors = io.StringIO(), io.StringIO()
        argv = ['check_desktop.py', '--suite', suite]
        if case:
            argv += ['--case', case]
        with ExitStack() as stack:
            stack.enter_context(redirect_stdout(output))
            stack.enter_context(redirect_stderr(errors))
            stack.enter_context(patch.object(driver.sys, 'argv', argv))
            stack.enter_context(patch.object(driver, 'preflight', side_effect=preflight))
            binary = stack.enter_context(patch.object(driver, 'resolve_binary', return_value=SOURCE))
            launched = stack.enter_context(patch.object(driver, 'launch_case', side_effect=outcomes))
            if empty:
                stack.enter_context(patch.object(driver.unittest.defaultTestLoader,
                                                'loadTestsFromTestCase', return_value=unittest.TestSuite()))
            code = driver.main()
        summary = json.loads(output.getvalue().splitlines()[-1])
        return code, {key: summary[key] for key in ('exercised', 'failed', 'unavailable')}, binary, launched, errors.getvalue()

    def test_preflight_missing_infrastructure_summarizes_all_required_unavailable(self):
        for error in (driver.RequiredUnavailable(SECRET), FileNotFoundError(SECRET), PermissionError(SECRET)):
            code, counts, binary, launch, _ = self.run_main(preflight=error)
            self.assertEqual(code, 1)
            self.assertEqual(counts, dict(exercised=0, failed=0, unavailable=5))
            binary.assert_not_called()
            launch.assert_not_called()

    def test_unexpected_preflight_errors_are_visible_failures_not_only_unavailable(self):
        code, counts, _, launch, _ = self.run_main(preflight=AssertionError(SECRET))
        self.assertEqual(code, 1)
        self.assertEqual(counts, dict(exercised=0, failed=1, unavailable=5))
        launch.assert_not_called()

    def test_case_unavailable_failure_success_and_skip_have_distinct_fail_closed_counts(self):
        outcomes = [None, driver.RequiredUnavailable(SECRET), AssertionError('assertion'),
                    RuntimeError('API error'), unittest.SkipTest('cannot skip mandatory positive')]
        code, counts, binary, launch, text = self.run_main(outcomes=outcomes)
        self.assertEqual(code, 1)
        self.assertEqual(counts, dict(exercised=3, failed=2, unavailable=2))
        self.assertEqual(launch.call_count, 5)
        binary.assert_called_once()
        self.assertNotIn('OK (skipped', text)

    def test_zero_cases_cannot_pass_and_required_positive_absence_is_not_exercised(self):
        code, counts, _, _, _ = self.run_main(empty=True)
        self.assertEqual((code, counts), (1, dict(exercised=0, failed=0, unavailable=5)))
        code, counts, _, _, _ = self.run_main(suite='guard', case='positive',
                                             outcomes=driver.RequiredUnavailable('positive absent'))
        self.assertEqual((code, counts), (1, dict(exercised=0, failed=0, unavailable=1)))

    def test_missing_active_worker_flows_to_unavailable_count_and_nonzero_exit(self):
        child = Mock(pid=PID)
        child.poll.return_value = 0
        def observe(*args, **kwargs):
            driver.wait_worker(child, SOURCE)
        with patch.object(driver, 'process_identity', return_value={'start': 1}):
            code, counts, _, _, _ = self.run_main(case='assessment-keep', outcomes=observe)
        self.assertEqual((code, counts), (1, dict(exercised=0, failed=0, unavailable=1)))

    def test_negative_guard_and_backend_rejection_cases_are_exercised_not_unavailable(self):
        for suite, count in [('guard', 7), ('tracer', 3), ('lifecycle', 5)]:
            code, counts, _, launch, _ = self.run_main(suite=suite)
            self.assertEqual((code, counts), (0, dict(exercised=count, failed=0, unavailable=0)))
            self.assertEqual(launch.call_count, count)

    def test_unavailable_transport_requires_typed_marker_and_never_hides_failures(self):
        marker = 'GSA_TEST_FAILURE=RequiredUnavailable;driver_lines=1'
        good = dict(exercised=1, failed=0, unavailable=0, actual='unavailable')
        for code, output, error in [(2, marker, driver.RequiredUnavailable),
                                    (2, marker + SECRET, AssertionError),
                                    (1, marker, AssertionError),
                                    (0, 'GSA_TEST_RESULT=' + json.dumps(dict(good, failed=1, unavailable=1)), AssertionError),
                                    (0, 'GSA_TEST_RESULT=' + json.dumps(dict(good, exercised=0, unavailable=1)), driver.RequiredUnavailable),
                                    (0, 'GSA_TEST_RESULT=' + json.dumps(dict(good, exercised=0)), AssertionError),
                                    (0, 'GSA_TEST_RESULT=' + json.dumps(good), None)]:
            with self.subTest(code=code, output=output), ExitStack() as stack:
                forwarded = io.StringIO()
                stack.enter_context(patch.object(driver, 'private_environment', return_value={}))
                stack.enter_context(patch.object(driver, 'private_bus_config', return_value=SOURCE))
                stack.enter_context(patch.object(driver, 'tool', return_value='/synthetic-tool'))
                stack.enter_context(patch.object(driver, 'bounded_run', return_value=(code, output)))
                stack.enter_context(redirect_stdout(forwarded))
                if error:
                    with self.assertRaises(error):
                        driver.launch_case(SOURCE, 'x11', 'strict-wayland-unavailable', None)
                else:
                    driver.launch_case(SOURCE, 'x11', 'strict-wayland-unavailable', None)
                if code != 0 and output == marker:
                    self.assertEqual(forwarded.getvalue().strip(), marker)
                self.assertNotIn(SECRET, forwarded.getvalue())

    def test_internal_required_unavailable_is_nonzero_and_payload_free(self):
        output = io.StringIO()
        with patch.object(driver, 'observe', side_effect=driver.RequiredUnavailable(SECRET)), \
                patch.object(driver.sys, 'argv', ['check_desktop.py', '--suite', 'guard', '--internal', 'observer']), \
                redirect_stdout(output):
            self.assertEqual(driver.main(), 2)
        self.assertNotIn(SECRET, output.getvalue())
        self.assertIn('GSA_TEST_FAILURE=RequiredUnavailable;', output.getvalue())


class HeadlessWaylandContracts(unittest.TestCase):
    def test_private_compositor_environment_and_cleanup_on_success_failure_or_early_exit(self):
        # A local listening socket models readiness; no compositor, bus or display
        # is started. The same cleanup must run when the test body is interrupted.
        for outcome in ('success', 'interrupted', 'exited'):
            with self.subTest(outcome=outcome), ExitStack() as stack:
                child = Mock(pid=PID)
                launched = []
                def launch(argv, **kwargs):
                    env = kwargs['env']
                    launched.append(kwargs)
                    self.assertIn('--virtual', argv)
                    self.assertNotIn('--replace', argv)
                    self.assertNotIn('--drm', argv)
                    for key in ('DISPLAY', 'WAYLAND_DISPLAY', 'WAYLAND_SOCKET',
                                'DBUS_SESSION_BUS_ADDRESS', 'AT_SPI_BUS_ADDRESS', 'XAUTHORITY'):
                        self.assertNotIn(key, env)
                    self.assertEqual(env['QT_QPA_PLATFORM'], 'offscreen')
                    self.assertEqual(env['LIBGL_ALWAYS_SOFTWARE'], '1')
                    self.assertEqual(env['DBUS_SYSTEM_BUS_ADDRESS'],
                                     'unix:path=' + env['XDG_RUNTIME_DIR'] + '/no-system-bus')
                    self.assertTrue(kwargs['start_new_session'])
                    self.assertTrue(kwargs['close_fds'])
                    listener = stack.enter_context(socket.socket(socket.AF_UNIX))
                    listener.bind(env['XDG_RUNTIME_DIR'] + '/wayland-test')
                    listener.listen(1)
                    return child
                stack.enter_context(patch.dict(os.environ, {
                    'DISPLAY': ':host', 'WAYLAND_DISPLAY': 'host-wayland',
                    'DBUS_SESSION_BUS_ADDRESS': 'host-bus', 'HOME': SECRET,
                }))
                stack.enter_context(patch.object(driver, 'tool', side_effect=lambda name: '/synthetic/' + name))
                stack.enter_context(patch.object(driver.subprocess, 'Popen', side_effect=launch))
                waiter = stack.enter_context(patch.object(driver.os, 'waitid',
                                                           return_value=object() if outcome == 'exited' else None))
                signals = stack.enter_context(patch.object(driver.os, 'killpg'))
                host = stack.enter_context(patch.object(driver, 'host_wayland_socket', side_effect=AssertionError))
                expected = {'interrupted': KeyboardInterrupt, 'exited': driver.RequiredUnavailable}.get(outcome)
                with (self.assertRaises(expected) if expected else ExitStack()):
                    with driver.headless_wayland() as endpoint:
                        self.assertTrue(Path(endpoint).is_socket())
                        if outcome == 'interrupted':
                            raise KeyboardInterrupt
                host.assert_not_called()
                waiter.assert_called_with(os.P_PID, PID, os.WEXITED | os.WNOHANG | os.WNOWAIT)
                self.assertEqual(signals.call_args_list, [((PID, signal.SIGTERM),), ((PID, signal.SIGKILL),)])
                child.wait.assert_called_once_with(timeout=5)
                self.assertTrue(launched[0]['stdout'].closed)
                self.assertFalse(Path(launched[0]['cwd']).exists())

    def test_headless_mode_reaches_the_case_and_is_not_reported_as_host_wayland(self):
        output = io.StringIO()
        argv = ['check_desktop.py', '--suite', 'guard', '--case', 'target-running',
                '--backend', 'wayland', '--wayland-display', 'headless']
        with patch.object(driver.sys, 'argv', argv), redirect_stdout(output), redirect_stderr(io.StringIO()), \
                patch.object(driver, 'preflight', return_value=None) as preflight, \
                patch.object(driver, 'resolve_binary', return_value=SOURCE), \
                patch.object(driver, 'launch_case') as launched:
            self.assertEqual(driver.main(), 0)
        preflight.assert_called_once_with('wayland', 'headless')
        launched.assert_called_once_with(SOURCE, 'wayland', 'target-running', None, 'guard',
                                         wayland_display='headless')
        self.assertEqual(json.loads(output.getvalue())['scope'], 'headless-wayland')


class AnnouncementContracts(unittest.TestCase):
    def listener(self):
        listener = driver.Announcements.__new__(driver.Announcements)
        listener.observer = SimpleNamespace(pid=PID, api=SimpleNamespace(Live=SimpleNamespace(POLITE=1)))
        listener.context = Mock()
        listener.context.pending.return_value = False
        listener.messages = []
        listener.error = None
        return listener

    def event(self, message, *, pid=PID, priority=1):
        return SimpleNamespace(source=Accessible(pid=pid), type='object:announcement',
                               detail1=priority, any_data=message)

    def test_callback_errors_propagate_without_retaining_private_or_foreign_payloads(self):
        for event in (self.event(SECRET), self.event('public', pid=9999),
                      self.event('public', priority=2)):
            listener = self.listener()
            listener.received(event, None)
            with self.assertRaises(AssertionError):
                listener.drain()
            self.assertEqual(listener.messages, [])

    def test_completion_requires_ordered_polite_start_and_result_without_repeats(self):
        listener = self.listener()
        self.assertFalse(listener.completed())
        listener.received(self.event(f'Starting assessment for {driver.TITLE}.'))
        self.assertFalse(listener.completed())
        listener.received(self.event(f'{driver.TITLE}. Partial result. Coverage is incomplete.'), None)
        self.assertTrue(listener.completed())
        listener.received(self.event('A toast appeared: Evidence copied'), None)
        self.assertFalse(listener.completed(copied=True))
        listener.received(self.event('Evidence copied'), None)
        self.assertTrue(listener.completed(copied=True))
        listener.received(self.event('Elapsed 00:01'), None)
        with self.assertRaises(AssertionError):
            listener.completed()


class KeyboardContracts(unittest.TestCase):
    def test_keyboard_suite_rejects_wayland_before_build_or_launch(self):
        for display in ('host', 'headless'):
            argv = ['check_desktop.py', '--suite', 'keyboard', '--backend', 'wayland',
                    '--wayland-display', display]
            with patch.object(driver.sys, 'argv', argv), redirect_stdout(io.StringIO()), \
                    patch.object(driver, 'preflight') as preflight, \
                    patch.object(driver, 'resolve_binary') as binary, \
                    patch.object(driver, 'launch_case') as launch:
                self.assertEqual(driver.main(), 1)
            preflight.assert_not_called()
            binary.assert_not_called()
            launch.assert_not_called()

    def test_key_events_require_matching_private_x11_display(self):
        for env in ({}, {'DISPLAY': ':1'}, {'DISPLAY': ':1', 'GSA_KEYBOARD_DISPLAY': ':2'},
                    {'DISPLAY': ':1', 'GSA_KEYBOARD_DISPLAY': ':1', 'WAYLAND_DISPLAY': 'host'}):
            observer = Mock()
            with patch.dict(os.environ, env, clear=True), self.assertRaises(AssertionError):
                driver.Keyboard(observer)
            observer.api.generate_keyboard_event.assert_not_called()

    def test_modifier_is_released_even_when_key_delivery_fails(self):
        observer = Mock()
        with patch.dict(os.environ, {'DISPLAY': ':1', 'GSA_KEYBOARD_DISPLAY': ':1'}, clear=True):
            keys = driver.Keyboard(observer)
        observer.api.generate_keyboard_event.side_effect = [True, False, True]
        with self.assertRaisesRegex(AssertionError, 'Key delivery failed'):
            keys.press('q', control=True)
        api = observer.api
        self.assertEqual(api.generate_keyboard_event.call_args_list, [
            ((4, None, api.KeySynthType.LOCKMODIFIERS),),
            ((driver.Keyboard.KEYS['q'], None, api.KeySynthType.SYM),),
            ((4, None, api.KeySynthType.UNLOCKMODIFIERS),),
        ])


class GuardOutcomeContracts(unittest.TestCase):
    setUp = SnapshotContracts.setUp
    advance = SnapshotContracts.advance

    @staticmethod
    def rows(*names):
        return [(Accessible(), name, '', 'label') for name in names]

    def test_heading_without_recovery_is_pending_then_exact_reason_is_required(self):
        for heading, reason in [('Assessment blocked', 'visibility-incomplete'),
                                ('Assessment aborted', 'startup-abort'),
                                ('Installation unavailable', 'invalid-target')]:
            with self.subTest(reason=reason):
                partial = self.rows(heading)
                complete = partial + self.rows(driver.GUARD_RECOVERY[reason])
                observer = observer_for(None)
                observer.snapshot = Mock(side_effect=[partial, complete])
                self.assertEqual(driver.guard_outcome_rows(observer, heading, reason), complete)
                self.assertEqual(observer.snapshot.call_count, 2)

    def test_every_different_actual_reason_fails_immediately_not_retry_until_expected(self):
        for other in set(driver.GUARD_RECOVERY) - {'visibility-incomplete'}:
            with self.subTest(other=other):
                observer = observer_for(None)
                observer.snapshot = Mock(return_value=self.rows('Assessment blocked', driver.GUARD_RECOVERY[other]))
                with self.assertRaisesRegex(AssertionError, 'exact expected recovery'):
                    driver.guard_outcome_rows(observer, 'Assessment blocked', 'visibility-incomplete')
                observer.snapshot.assert_called_once()
        self.assertFalse(self.sleeps)

    def test_persistent_missing_or_unknown_recovery_and_missing_heading_time_out(self):
        for names in [[], ['Assessment blocked'], ['Assessment blocked', 'Unknown reason'],
                      [driver.GUARD_RECOVERY['visibility-incomplete']],
                      ['Assessment blocked', 'Collection could not start safely.']]:
            with self.subTest(names=names):
                self.now = 0.0
                observer = observer_for(None)
                observer.snapshot = Mock(return_value=self.rows(*names))
                with patch.object(driver, 'STATE_SECONDS', .1), self.assertRaisesRegex(AssertionError, 'Required native state absent'):
                    driver.guard_outcome_rows(observer, 'Assessment blocked', 'visibility-incomplete')
                self.assertAlmostEqual(self.now, .1)

    def test_recovery_api_errors_remain_fatal_without_resampling(self):
        observer = observer_for(None)
        error = RuntimeError(SECRET)
        observer.snapshot = Mock(side_effect=error)
        with self.assertRaises(RuntimeError) as raised:
            driver.guard_outcome_rows(observer, 'Assessment blocked', 'visibility-incomplete')
        self.assertIs(raised.exception, error)
        observer.snapshot.assert_called_once()
        self.assertFalse(self.sleeps)


class WorkerTransitionContracts(unittest.TestCase):
    binary, pid = '/synthetic-bin', PID + 1
    worker_argv = b'/synthetic-bin\0--__inspection-worker-v1\0' + str(PID).encode() + b'\0' + b'10\0'

    @contextmanager
    def observation(self, payloads, *, before=None, after=None, same_exe=True, hardened=True):
        phase = dict(index=0, read=False, now=0.0)
        child = Mock(pid=PID)
        child.poll.return_value = None
        tasks, task, children, cmdline, exe, status = [Mock() for _ in range(6)]
        tasks.iterdir.return_value = [task]
        task.__truediv__ = Mock(return_value=children)
        children.read_bytes.return_value = str(self.pid).encode()
        def opened(*args, **kwargs):
            phase['read'] = True
            return io.BytesIO(payloads[min(phase['index'], len(payloads) - 1)])
        cmdline.open.side_effect = opened
        exe.samefile.return_value = same_exe
        if isinstance(hardened, list):
            status.read_bytes.side_effect = [b'NoNewPrivs:\t1' if value else b'NoNewPrivs:\t0' for value in hardened]
        else:
            status.read_bytes.return_value = b'NoNewPrivs:\t1' if hardened else b'NoNewPrivs:\t0'
        base = dict(start=20, state=b'R', parent=PID, group=self.pid)
        def identity(pid):
            if pid == PID:
                return dict(start=10, group=100)
            changes = after if phase['read'] else before
            return dict(base, **(changes or {}))
        def advance(seconds):
            phase.update(index=phase['index'] + 1, read=False, now=phase['now'] + seconds)
        paths = {f'/proc/{PID}/task': tasks, f'/proc/{self.pid}/cmdline': cmdline,
                 f'/proc/{self.pid}/exe': exe, f'/proc/{self.pid}/status': status}
        with ExitStack() as stack:
            stack.enter_context(patch.object(driver, 'Path', side_effect=paths.__getitem__))
            stack.enter_context(patch.object(driver, 'process_identity', side_effect=identity))
            stack.enter_context(patch.object(driver.time, 'monotonic', lambda: phase['now']))
            stack.enter_context(patch.object(driver.time, 'sleep', side_effect=advance))
            stack.enter_context(patch.object(driver, 'STATE_SECONDS', .006))
            owned = stack.enter_context(patch.object(driver, 'OwnedWorker'))
            yield child, owned, cmdline, status, phase

    def test_empty_exec_sample_never_hands_off_until_exact_hardened_worker(self):
        with self.observation([b'', self.worker_argv]) as (child, owned, cmdline, status, phase):
            self.assertIs(driver.wait_worker(child, self.binary), owned.return_value)
            self.assertEqual(cmdline.open.call_count, 2)
            status.read_bytes.assert_called_once()
            owned.assert_called_once_with(self.pid, dict(start=20, state=b'R', parent=PID, group=self.pid))
            self.assertEqual(phase['index'], 1)

    def test_persistent_empty_and_unhardened_worker_exhaust_original_deadline(self):
        for payload, hardened in [(b'', True), (self.worker_argv, False)]:
            with self.subTest(empty=not payload), self.observation([payload], hardened=hardened) as state:
                child, owned, _, status, phase = state
                with self.assertRaises(driver.RequiredUnavailable):
                    driver.wait_worker(child, self.binary)
                owned.assert_not_called()
                self.assertAlmostEqual(phase['now'], .006)
                if not payload:
                    status.read_bytes.assert_not_called()

    def test_empty_transition_rejects_identity_image_and_group_mismatch(self):
        for options in [dict(before={'parent': PID + 2}), dict(after={'parent': PID + 2}),
                        dict(before={'group': 999}), dict(after={'group': 999}), dict(after={'group': 100}),
                        dict(after={'start': 21}), dict(same_exe=False)]:
            with self.subTest(options=options), self.observation([b'', self.worker_argv], **options) as state:
                child, owned, cmdline, status, _ = state
                with self.assertRaises(AssertionError):
                    driver.wait_worker(child, self.binary)
                cmdline.open.assert_called_once()  # reject THIS phase, not a later bad worker
                owned.assert_not_called()
                status.read_bytes.assert_not_called()

    def test_nonempty_partial_unexpected_or_overbound_argv_stays_fatal(self):
        for payload in [b'\0', b'/synthetic-bi', self.worker_argv[:-4], b'x' * 65537,
                        b'/other\0' + self.worker_argv.split(b'\0', 1)[1],
                        self.worker_argv + b'extra\0']:
            with self.subTest(size=len(payload)), self.observation([b'', payload]) as state:
                child, owned, cmdline, _, _ = state
                with self.assertRaises(AssertionError):
                    driver.wait_worker(child, self.binary)
                self.assertEqual(cmdline.open.call_count, 2)
                owned.assert_not_called()

    def test_valid_worker_identity_is_rechecked_before_pidfd_handoff(self):
        for after in [dict(start=21), dict(parent=PID + 2), dict(group=999), dict(group=100)]:
            with self.subTest(after=after), self.observation([self.worker_argv], after=after) as state:
                child, owned, _, _, _ = state
                with self.assertRaises(AssertionError):
                    driver.wait_worker(child, self.binary)
                owned.assert_not_called()

    def test_exec_group_transition_and_hardening_are_observed_before_admission(self):
        with self.observation([b'', self.worker_argv, self.worker_argv],
                              before={'group': 100}, hardened=[False, True]) as state:
            child, owned, cmdline, status, _ = state
            self.assertIs(driver.wait_worker(child, self.binary), owned.return_value)
            self.assertEqual(cmdline.open.call_count, 3)
            self.assertEqual(status.read_bytes.call_count, 2)
            owned.assert_called_once_with(self.pid, dict(start=20, state=b'R', parent=PID, group=self.pid))


class LifecycleContracts(unittest.TestCase):
    def test_worker_observation_waits_through_only_the_known_fork_image(self):
        binary, pid = '/synthetic-bin', PID + 1
        worker_argv = b'/synthetic-bin\0--__inspection-worker-v1\0' + str(PID).encode() + b'\0' + b'10\0'
        for first, parent_pid, group, same_exe, valid in [
            (b'/synthetic-bin\0', PID, 100, True, True),
            (b'/synthetic-bin\0', PID, pid, True, True),
            (b'/synthetic-bin\0--unexpected\0', PID, pid, True, False),
            (b'/synthetic-bin\0', PID + 2, pid, True, False),
            (b'/synthetic-bin\0', PID, 999, True, False),
            (b'/synthetic-bin\0', PID, pid, False, False),
        ]:
            with self.subTest(first=first, parent=parent_pid, group=group, exe=same_exe):
                child = Mock(pid=PID)
                child.poll.return_value = None
                tasks, task, children, cmdline, exe, status = [Mock() for _ in range(6)]
                tasks.iterdir.return_value = [task]
                task.__truediv__ = Mock(return_value=children)
                children.read_bytes.return_value = str(pid).encode()
                cmdline.open.side_effect = [io.BytesIO(first), io.BytesIO(worker_argv)]
                exe.samefile.return_value = same_exe
                status.read_bytes.return_value = b'NoNewPrivs:\t1'
                paths = {f'/proc/{PID}/task': tasks, f'/proc/{pid}/cmdline': cmdline,
                         f'/proc/{pid}/exe': exe, f'/proc/{pid}/status': status}
                identities = [dict(start=10, group=100), dict(start=20, state=b'S', parent=parent_pid, group=group),
                              dict(start=20, state=b'S', parent=PID, group=pid)]
                reads = [identities[0], identities[1], identities[1], identities[2], identities[2]]
                with patch.object(driver, 'Path', side_effect=paths.__getitem__), \
                        patch.object(driver, 'process_identity', side_effect=reads), \
                        patch.object(driver.time, 'sleep'), patch.object(driver, 'OwnedWorker') as owned:
                    if valid:
                        self.assertIs(driver.wait_worker(child, binary), owned.return_value)
                        owned.assert_called_once_with(pid, identities[-1])
                        self.assertEqual(cmdline.open.call_count, 2)
                    else:
                        with self.assertRaises(AssertionError):
                            driver.wait_worker(child, binary)
                        owned.assert_not_called()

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
