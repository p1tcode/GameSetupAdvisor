#!/usr/bin/env python3
"""Explicit single-case diagnostic, NOT native acceptance or permission to launch.

Supply --binary, --expected-sha256, --suite lifecycle --case assessment-quit
--backend wayland. --frame-mode no-vsync is a diagnostic intervention only.
Uses the driver's private session/owned cleanup. No raw protocol is retained.
Display-free regression tests do not invoke this CLI's native launcher.
"""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import selectors
import subprocess
import sys
import threading
import time

SOURCE = Path(__file__).resolve().with_name('check_desktop.py')
SPEC = importlib.util.spec_from_file_location('publication_driver', SOURCE)
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)
MODES = ('baseline', 'no-vsync')
MARKS = ('before-close', 'first-heading', 'confirmation-end', 'app-cleanup', 'worker-cleanup')
READER_STAGES = ('register', 'read', 'bounds', 'privacy', 'protocol', 'diagnostic',
                 'eof', 'deadline', 'close')
ERROR_STAGES = ('startup', 'observation', 'mark', 'join', 'cancel', 'publish',
                'application', 'artifact', 'cleanup', 'emit')
KINDS = (*driver.FAILURE_KINDS, 'KeyboardInterrupt', 'SystemExit', 'BaseException')
COUNTERS = ('protocol_lines', 'toplevels', 'configures', 'acks', 'commits',
            'buffer_commits', 'null_commits', 'frame_requests', 'frame_done',
            'enters', 'leaves', 'heading_samples')
CLEANUP_FLAGS = ('app_reaped', 'worker_absent', 'reader_joined', 'pipe_closed',
                 'artifact_unchanged', 'backend_verified')
FLAGS = (*CLEANUP_FLAGS, 'buffer_attached', 'frame_pending', 'reader_eof',
         'app_live', 'app_same', 'worker_live', 'worker_owned', 'worker_stopped', 'failure_marker')
PREFIX = 'GSA_PUBLICATION='
ERROR_PREFIX = 'GSA_PUBLICATION_ERRORS='
MAX_BYTES = 8 * 1024 * 1024
MAX_LINE = 16384
JOIN_SECONDS = 1


def error_kind(error):
    kind = type(error).__name__
    if kind in KINDS:
        return kind
    return 'OSError' if isinstance(error, OSError) else 'Exception'


def error_info(error, stage):
    """No messages, traceback text, filenames, locals or arbitrary type names."""
    if error is None:
        return None
    kinds, seen = [], set()
    while error is not None and id(error) not in seen and len(kinds) < 4:
        seen.add(id(error))
        kinds.append(error_kind(error))
        error = error.__cause__ if error.__cause__ is not None else error.__context__
    return dict(stage=stage, kinds=kinds, truncated=error is not None)


def safe_diagnostics(output):
    """Validate every prefixed record; a forged prefix is not trusted evidence."""
    def flags(value, keys):
        return (type(value) is dict and value.keys() == set(keys)
                and all(type(v) is bool for v in value.values()))

    def info(value, stages):
        return (type(value) is dict and value.keys() == {'stage', 'kinds', 'truncated'}
                and value['stage'] in stages and type(value['kinds']) is list
                and 1 <= len(value['kinds']) <= 4 and all(k in KINDS for k in value['kinds'])
                and type(value['truncated']) is bool)

    def unique(pairs):
        value = {}
        for key, item in pairs:
            if key in value:
                raise ValueError('Duplicate diagnostic key')
            value[key] = item
        return value

    records, stages = [], set()
    for line in output.splitlines():
        prefix = next((p for p in (PREFIX, ERROR_PREFIX) if line.startswith(p)), None)
        if prefix is None:
            continue
        driver.require(len(line) <= 4096, 'Publication transport size bound exceeded')
        try:
            value = json.loads(line[len(prefix):], object_pairs_hook=unique)
        except ValueError:
            raise AssertionError('Invalid publication JSON') from None
        driver.require(type(value) is dict, 'Invalid publication record')
        common = (value.get('mode') in MODES and type(value.get('expected_sha256')) is str
                  and re.fullmatch(r'[0-9a-f]{64}', value['expected_sha256']))
        if prefix == PREFIX:
            valid = (value.keys() == {'mode', 'expected_sha256', 'stage', 'counts', 'flags'}
                     and value['stage'] in MARKS and flags(value['flags'], FLAGS)
                     and type(value['counts']) is dict and value['counts'].keys() == set(COUNTERS)
                     and all(type(v) is int and 0 <= v <= 1_000_000 for v in value['counts'].values()))
            stage = value.get('stage')
        else:
            valid = (value.keys() == {'mode', 'expected_sha256', 'reader', 'primary', 'secondary',
                                     'overflow', 'cleanup'}
                     and (value['reader'] is None or info(value['reader'], READER_STAGES))
                     and (value['primary'] is None or info(value['primary'], ERROR_STAGES))
                     and type(value['secondary']) is list and len(value['secondary']) <= 4
                     and all(info(v, ERROR_STAGES) for v in value['secondary'])
                     and type(value['overflow']) is bool and flags(value['cleanup'], CLEANUP_FLAGS))
            stage = 'errors'
        driver.require(common and valid, 'Invalid publication transport schema')
        driver.require(stage not in stages, 'Duplicate publication record')
        stages.add(stage)
        records.append(prefix + json.dumps(value, sort_keys=True))
    driver.require(len(records) <= len(MARKS) + 1, 'Publication record bound exceeded')
    return records


class ProtocolFacts:
    """Mapping prerequisites and frame scheduling, NEVER visibility/scanout proof.

    Only the single owned xdg toplevel is correlated. Sync/cursor callbacks do
    not count as its frames. Bounded IDs/serials are transient, never exported.
    """
    HEADER = re.compile(rb'^\[[0-9:. ]+\]\s*(?:\{[^}\r\n]{0,128}\}\s*)?(->\s*)?([a-z0-9_]+)'
                        rb'(?:\[[^\]\r\n]{0,128}\])?[#@]([0-9]{1,10})'
                        rb'\.([a-z0-9_]+)\((.*)\)$')

    def __init__(self):
        self.counts = dict.fromkeys(COUNTERS, 0)
        self.surfaces, self.xdg, self.frames = set(), {}, {}
        self.top = None
        self.serials = []
        self.acked = self.buffer = False
        self.pending_buffer = None

    def add(self, key):
        self.counts[key] += 1
        driver.require(self.counts[key] <= 1_000_000, 'Protocol count limit exceeded')

    @staticmethod
    def args(pattern, value):
        match = re.fullmatch(pattern, value)
        driver.require(match is not None, 'Unsupported relevant protocol shape')
        return tuple(int(v) for v in match.groups())

    def line(self, line):
        line = re.sub(rb'\x1b\[[0-9;]*m', b'', line).strip()
        match = self.HEADER.fullmatch(line)
        if match is None:
            driver.require(not re.match(rb'^\[[0-9:. ]+\]', line), 'Unsupported protocol log format')
            return False
        outgoing, interface, raw_id, method, args = match.groups()
        oid, outgoing = int(raw_id), bool(outgoing)
        self.add('protocol_lines')
        driver.require((interface, method) != (b'wl_display', b'error'), 'Wayland protocol error')
        if outgoing and (interface, method) == (b'wl_compositor', b'create_surface'):
            sid, = self.args(rb'new id wl_surface[#@]([0-9]+)', args)
            self.surfaces.add(sid)
            driver.require(len(self.surfaces) <= 32, 'Owned surface bound exceeded')
        elif outgoing and (interface, method) == (b'xdg_wm_base', b'get_xdg_surface'):
            xid, sid = self.args(rb'new id xdg_surface[#@]([0-9]+), wl_surface[#@]([0-9]+)', args)
            driver.require(sid in self.surfaces and len(self.xdg) < 32, 'Uncorrelated role surface')
            self.xdg[xid] = sid
        elif outgoing and (interface, method) == (b'xdg_surface', b'get_toplevel'):
            self.args(rb'new id xdg_toplevel[#@]([0-9]+)', args)
            driver.require(oid in self.xdg and self.top is None, 'Missing or ambiguous owned toplevel')
            self.top = self.xdg[oid]
            self.add('toplevels')
        elif interface == b'xdg_surface' and self.xdg.get(oid) == self.top and self.top is not None:
            if not outgoing and method == b'configure':
                serial, = self.args(rb'([0-9]+)', args)
                self.serials.append(serial)
                driver.require(len(self.serials) <= 256, 'Configure backlog bound exceeded')
                self.add('configures')
            elif outgoing and method == b'ack_configure':
                serial, = self.args(rb'([0-9]+)', args)
                driver.require(serial in self.serials, 'Unmatched configure acknowledgement')
                self.serials = self.serials[self.serials.index(serial) + 1:]
                self.acked = True
                self.add('acks')
        elif interface == b'wl_surface' and oid == self.top:
            if outgoing and method == b'attach':
                driver.require(re.fullmatch(rb'(?:wl_buffer[#@][0-9]+|nil|null), -?[0-9]+, -?[0-9]+', args),
                               'Unsupported buffer attach shape')
                self.pending_buffer = args.startswith(b'wl_buffer')
            elif outgoing and method == b'frame':
                fid, = self.args(rb'new id wl_callback[#@]([0-9]+)', args)
                driver.require(fid not in self.frames and len(self.frames) < 10000, 'Frame callback bound exceeded')
                self.frames[fid] = False
                self.add('frame_requests')
            elif outgoing and method == b'commit':
                driver.require(args == b'', 'Invalid surface commit')
                if self.pending_buffer is not None:
                    self.buffer = self.pending_buffer
                    if not self.buffer:
                        self.add('null_commits')
                    self.pending_buffer = None
                self.add('commits')
                if self.buffer:
                    driver.require(self.acked, 'Buffer committed before configure acknowledgement')
                    self.add('buffer_commits')
                self.frames = dict.fromkeys(self.frames, True)
            elif not outgoing and method in (b'enter', b'leave'):
                self.add('enters' if method == b'enter' else 'leaves')
            elif outgoing and method == b'destroy':
                self.buffer = False
        elif not outgoing and interface == b'wl_callback' and method == b'done' and oid in self.frames:
            driver.require(self.frames.pop(oid), 'Frame callback completed before commit')
            self.args(rb'([0-9]+)', args)
            self.add('frame_done')
        return True


class Capture:
    """Owned by the driver INSIDE the log context, outside its process finally.

    The reader never accesses the log. It reduces stderr to bounded facts/known
    tokens in memory; only the owner publishes tokens to the live sink. Parser
    faults latch a finite error and keep draining/discarding, not closing a live
    producer's pipe. EOF/join failures remain fatal, never partial success.
    """
    def __init__(self, config, args, sandbox, log):
        self.config, self.args, self.sandbox, self.log = config, args, sandbox, log
        self.child = self.worker = self.start = self.thread = None
        self.lock, self.stop = threading.Lock(), threading.Event()
        self.facts = ProtocolFacts()
        self.reader_error, self.secondary, self.overflow = None, [], False
        self.reader_stage = 'register'
        self.body_stage = 'startup'
        self.eof = self.failure_marker = self.artifact_unchanged = self.backend_verified = False
        self.bytes = self.diagnostic_bytes = self.published = 0
        self.published_failure = False
        self.tokens, self.marks = [], set()
        self.private = tuple(s.encode() for s in (*driver.PRIVATE, str(sandbox)))

    def __enter__(self):
        return self

    def launch(self):
        self.config.verify_binary(self.args.binary)
        env = dict(os.environ)
        driver.require(env.get('GDK_BACKEND') == 'wayland' and env.get('GSK_RENDERER') == 'cairo',
                       'Diagnostic requires original Wayland/Cairo case')
        driver.require('GDK_DEBUG' not in env and 'WAYLAND_DEBUG' not in env, 'Inherited debugging rejected')
        env['WAYLAND_DEBUG'] = 'client'
        if self.config.mode == 'no-vsync':
            env['GDK_DEBUG'] = 'no-vsync'
        self.child = subprocess.Popen([self.args.binary], env=env, cwd=self.sandbox,
                                      stdout=self.log, stderr=subprocess.PIPE, close_fds=True)
        self.start = driver.process_identity(self.child.pid)
        driver.require(self.start is not None, 'Owned application vanished at launch')
        self.thread = threading.Thread(target=self.drain, daemon=True)
        self.thread.start()
        return self.child

    def observer(self):
        self.body_stage = 'observation'
        return self.config.observer_type(self.child.pid, self)

    def latch_reader(self, error):
        if self.reader_error is None:
            self.reader_error = error_info(error, self.reader_stage)

    def add_secondary(self, error, stage):
        if len(self.secondary) < 4:
            self.secondary.append(error_info(error, stage))
        else:
            self.overflow = True

    def cleanup(self, action):
        try:
            action()
        except BaseException as error:
            self.add_secondary(error, 'cleanup')

    def consume(self, line):
        self.reader_stage = 'privacy'
        driver.require(not any(secret in line for secret in self.private), 'Private diagnostic value')
        self.reader_stage = 'protocol'
        if self.facts.line(line):
            return
        self.reader_stage = 'diagnostic'
        self.diagnostic_bytes += len(line) + 1
        driver.require(self.diagnostic_bytes <= driver.MAX_OUTPUT, 'Application diagnostic output limit exceeded')
        driver.require(not (b'no-vsync' in line and b'GDK_DEBUG' in line), 'Unsupported diagnostic control')
        if line.startswith(b'GSA_DISPLAY_BACKEND='):
            driver.require(line in (b'GSA_DISPLAY_BACKEND=wayland', b'GSA_DISPLAY_BACKEND=x11'),
                           'Unexpected backend token')
            driver.require(len(self.tokens) < 8, 'Backend token bound exceeded')
            self.tokens.append(line)
        if b'Desktop operation failed.' in line:
            self.failure_marker = True

    def drain(self):
        pending = bytearray()
        try:
            with selectors.DefaultSelector() as selector:
                self.reader_stage = 'register'
                selector.register(self.child.stderr, selectors.EVENT_READ)
                os.set_blocking(self.child.stderr.fileno(), False)
                deadline = time.monotonic() + driver.SCENARIO_SECONDS
                while not self.stop.is_set():
                    self.reader_stage = 'deadline'
                    driver.require(time.monotonic() < deadline, 'Reader deadline exceeded')
                    for key, _ in selector.select(.05):
                        self.reader_stage = 'read'
                        chunk = os.read(key.fd, 8192)
                        with self.lock:
                            if not chunk:
                                self.reader_stage = 'eof'
                                if pending:
                                    self.latch_reader(AssertionError('Partial line at EOF'))
                                self.eof = True
                                return
                            self.bytes += len(chunk)
                            try:
                                self.reader_stage = 'bounds'
                                driver.require(self.bytes <= MAX_BYTES, 'Protocol byte limit exceeded')
                                if self.reader_error is None:
                                    pending.extend(chunk)
                                    while b'\n' in pending:
                                        line, _, rest = pending.partition(b'\n')
                                        pending = bytearray(rest)
                                        self.reader_stage = 'bounds'
                                        driver.require(len(line) <= MAX_LINE, 'Protocol line limit exceeded')
                                        self.consume(bytes(line))
                                    self.reader_stage = 'bounds'
                                    driver.require(len(pending) <= MAX_LINE, 'Protocol line limit exceeded')
                            except BaseException as error:
                                self.latch_reader(error)
                            if self.reader_error is not None:
                                pending.clear()  # keep draining, but never retain failed payloads
                self.reader_stage = 'eof'
                with self.lock:
                    self.latch_reader(AssertionError('Reader cancelled before EOF'))
        except BaseException as error:
            with self.lock:
                self.latch_reader(error)
        finally:
            try:
                self.child.stderr.close()
            except BaseException as error:
                with self.lock:
                    self.reader_stage = 'close'
                    self.latch_reader(error)

    def check(self):
        with self.lock:
            driver.require(self.reader_error is None, 'Independent protocol telemetry invalid')
        driver.require(not self.secondary and not self.overflow, 'Diagnostic secondary failure')

    def _publish(self):
        with self.lock:
            tokens = list(self.tokens)
            failure = self.failure_marker
        self.log.seek(0, os.SEEK_END)
        for token in tokens[self.published:]:
            self.log.write(token + b'\n')
        if failure and not self.published_failure:
            self.log.write(b'Desktop operation failed.\n')
            self.published_failure = True
        self.log.flush()
        self.published = len(tokens)

    def publish(self):
        if self.child is not None and self.child.poll() is not None:
            self.join_reader()  # never wait for EOF from a still-live producer
        self.check()
        self._publish()

    def cleanup_flags(self):
        return dict(app_reaped=bool(self.child and self.child.returncode is not None),
                    worker_absent=bool(self.worker and self.worker.same_process() is None),
                    reader_joined=bool(self.thread and not self.thread.is_alive()),
                    pipe_closed=bool(self.child and self.child.stderr.closed),
                    artifact_unchanged=self.artifact_unchanged, backend_verified=self.backend_verified)

    def emit(self, prefix, record):
        line = prefix + json.dumps(dict(mode=self.config.mode, expected_sha256=self.config.expected, **record),
                                   sort_keys=True)
        driver.require(safe_diagnostics(line) == [line], 'Invalid outgoing publication record')
        print(line, flush=True)

    def mark(self, stage):
        self.check()
        driver.require(stage not in self.marks, 'Duplicate publication stage')
        current = driver.process_identity(self.child.pid)
        worker = self.worker.same_process() if self.worker else None
        same = bool(current and self.start and current['start'] == self.start['start'])
        with self.lock:
            if stage in ('before-close', 'first-heading', 'confirmation-end'):
                driver.require(self.facts.counts['toplevels'] == 1, 'Independent toplevel evidence missing')
            flags = dict(self.cleanup_flags(), buffer_attached=self.facts.buffer,
                         frame_pending=bool(self.facts.frames), reader_eof=self.eof,
                         app_live=bool(same and current['state'] != b'Z'), app_same=same,
                         worker_live=bool(worker and worker['state'] != b'Z'),
                         worker_owned=bool(worker and worker['parent'] == self.child.pid
                                           and worker['group'] == self.worker.pid),
                         worker_stopped=bool(worker and worker['state'] == b'T'),
                         failure_marker=self.failure_marker)
            counts = dict(self.facts.counts)
        self.emit(PREFIX, dict(stage=stage, counts=counts, flags=flags))
        self.marks.add(stage)

    def join_reader(self):
        if self.thread is None or self.thread.ident is None:
            if self.child is not None:
                self.child.stderr.close()
            return
        self.thread.join(timeout=JOIN_SECONDS)
        if self.thread.is_alive():
            self.add_secondary(AssertionError('Reader EOF deadline exceeded'), 'join')
            self.stop.set()
            self.thread.join(timeout=JOIN_SECONDS)
        driver.require(not self.thread.is_alive(), 'Reader did not stop')

    def __exit__(self, kind, primary, traceback):
        # The driver's process/worker finally runs before this point. If launch
        # itself failed after Popen, its local child variable may still be None.
        if self.child is not None and self.child.poll() is None:
            try:
                driver.terminate_owned(self.child)
            except BaseException as error:
                self.add_secondary(error, 'cleanup')
        for stage, operation in (('join', self.join_reader), ('publish', self._publish)):
            try:
                operation()
            except BaseException as error:
                self.add_secondary(error, stage)
        if self.child is not None:
            try:
                driver.application_diagnostics(self.log, self.sandbox, self.args.backend)
                self.backend_verified = True
            except BaseException as error:
                self.add_secondary(error, 'application')
        try:
            self.config.verify_binary(self.args.binary)
            self.artifact_unchanged = True
        except BaseException as error:
            self.add_secondary(error, 'artifact')
        if self.child is not None and self.reader_error is None and not self.secondary:
            try:
                self.mark('app-cleanup')
                if self.worker is not None:
                    self.mark('worker-cleanup')
            except BaseException as error:
                self.add_secondary(error, 'mark')
        failed = self.reader_error is not None or bool(self.secondary) or self.overflow
        if primary is not None or failed:
            try:
                self.emit(ERROR_PREFIX, dict(reader=self.reader_error,
                                            primary=error_info(primary, self.body_stage),
                                            secondary=list(self.secondary), overflow=self.overflow,
                                            cleanup=self.cleanup_flags()))
            except BaseException:
                # Do not replace an existing primary even if its diagnostic
                # output fails. With no primary, an output error stays fatal.
                if primary is None:
                    raise
        if primary is None and failed:
            raise AssertionError('Publication diagnostic failed')
        return False  # preserve the original primary, never raise a replacement


class DiagnosticObserver(driver.Observer):
    def __init__(self, pid, capture):
        super().__init__(pid)
        self.capture = capture

    def snapshot(self, deadline):
        self.capture.check()
        rows = super().snapshot(deadline)
        self.capture.check()
        trace = self.confirmation_trace
        if trace is not None and trace.complete_flags['assessment_heading']:
            with self.capture.lock:
                self.capture.facts.add('heading_samples')
            if 'first-heading' not in self.capture.marks:
                self.capture.mark('first-heading')
        return rows

    def activate(self, rows, name, roles):
        if name == 'Close':
            self.capture.mark('before-close')
        return super().activate(rows, name, roles)

    def wait(self, predicate, label, *, required_positive=False):
        confirming = self.confirmation_trace is not None
        try:
            result = super().wait(predicate, label, required_positive=required_positive)
        except BaseException:
            if confirming:
                try:
                    self.capture.mark('confirmation-end')
                except BaseException as secondary:
                    self.capture.add_secondary(secondary, 'mark')
            raise
        if confirming:
            self.capture.mark('confirmation-end')
        return result


class Configuration:
    entrypoint = Path(__file__).resolve()
    capture_type = Capture
    observer_type = DiagnosticObserver

    def __init__(self, expected, mode='baseline'):
        driver.require(mode in MODES and type(expected) is str
                       and re.fullmatch(r'[0-9a-f]{64}', expected), 'Invalid diagnostic configuration')
        self.mode, self.expected = mode, expected

    def validate(self, args):
        driver.require(args.suite == 'lifecycle' and args.case == 'assessment-quit'
                       and args.backend == 'wayland' and args.binary,
                       'Only one explicit Wayland assessment-quit diagnostic is supported')
        self.verify_binary(args.binary)

    def verify_binary(self, binary):
        with Path(binary).open('rb') as source:
            digest = hashlib.file_digest(source, 'sha256').hexdigest()
        driver.require(digest == self.expected, 'Diagnostic binary hash mismatch')

    def environment(self):
        return dict(GSA_PUBLICATION_MODE=self.mode, GSA_PUBLICATION_SHA256=self.expected)

    def capture(self, args, sandbox, log):
        return self.capture_type(self, args, sandbox, log)

    def forward(self, output, code):
        records = safe_diagnostics(output)
        # A forged positive exit must not launder a diagnosed reader/cleanup error.
        for line in records:
            prefix = ERROR_PREFIX if line.startswith(ERROR_PREFIX) else PREFIX
            value = json.loads(line[len(prefix):])
            driver.require(value['mode'] == self.mode and value['expected_sha256'] == self.expected,
                           'Publication provenance mismatch')
            driver.require(prefix != ERROR_PREFIX or code != 0, 'Failure record with successful exit')
        if code == 0:
            cleanups = [json.loads(line[len(PREFIX):]) for line in records
                        if line.startswith(PREFIX) and json.loads(line[len(PREFIX):])['stage'] == 'app-cleanup']
            driver.require(len(cleanups) == 1 and all(cleanups[0]['flags'][key] for key in
                           ('app_reaped', 'reader_joined', 'pipe_closed', 'artifact_unchanged',
                            'backend_verified', 'reader_eof')),
                           'Successful diagnostic lacks complete owned evidence')
        return records


def main():
    parser = argparse.ArgumentParser(description=__doc__, add_help=False)
    parser.add_argument('--frame-mode', choices=MODES, default=os.environ.get('GSA_PUBLICATION_MODE', 'baseline'))
    parser.add_argument('--expected-sha256', default=os.environ.get('GSA_PUBLICATION_SHA256'))
    args, rest = parser.parse_known_args()
    try:
        config = Configuration(args.expected_sha256, args.frame_mode)
    except Exception as error:
        print(driver.failure_diagnostic(error), flush=True)
        return 1
    sys.argv = [sys.argv[0], *rest]
    return driver.main(diagnostics=config)


if __name__ == '__main__':
    sys.exit(main())
