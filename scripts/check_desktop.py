#!/usr/bin/env python3
"""Actual native desktop tracer. Synthetic inputs; never observe the user's bus.

Host Wayland is deliberately display-connected but session/accessibility-private.
Headless Wayland uses a private virtual KWin compositor with no host display.
No host clipboard, URL activation, host input injection or alternate worker executable.
Keyboard input is restricted to the owned Xvfb display.
The default X11 lane uses an isolated Xvfb display; host Wayland is opt-in.
"""
import argparse
import ctypes
from contextlib import contextmanager, nullcontext
import hashlib
import json
import os
import re
from pathlib import Path
import selectors
import shutil
import signal
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = Path(__file__).resolve()
PYTHON = Path('/usr/bin/python3')  # Distro GI, not the build environment's venv.
STATE_SECONDS = 15
SCENARIO_SECONDS = 120
MAX_OUTPUT = 1024 * 1024
MAX_NODES = 10_000
TITLE = 'Synthetic Observatory Ω'
PRIVATE = ('SYNTHETIC_SECRET_DO_NOT_EXPORT', 'PRIVATE-INSTALL', '76561199999999999')
FAILURE_KINDS = ('AssertionError', 'AttributeError', 'ImportError', 'OSError',
                 'RuntimeError', 'TimeoutError', 'TypeError', 'ValueError', 'Exception', 'GLibError',
                 'RequiredUnavailable')
ERROR_DOMAINS = ('atspi_error', 'g-dbus-error-quark', 'g-io-error-quark', 'other')
LIFECYCLE_CASES = ('idle-close', 'assessment-keep',
                   'assessment-quit', 'assessment-terminate', 'worker-failure-quit')
GUARD_CASES = ('positive', 'target-running', 'startup-abort', 'hostile-desktop',
               'hostile-worker', 'invalid-target', 'visibility-incomplete')
WORKER_FLAG = b'--__inspection-worker-v1'
GUARD_RECOVERY = {
    'target-running': 'The selected game is running. Close the game, then choose Retry.',
    'startup-abort': 'A game process was detected during collection. Close the game, then choose Retry. Advice from this attempt is withheld.',
    'visibility-incomplete': 'A process could not be read consistently, so collection stopped. Choose Retry; if it repeats, copy Assessment details.',
    'host-visibility': 'Collection is unavailable in this launch environment. Open the installed application directly as your normal user, outside a container, then choose Retry.',
    'monitor-stale': 'Game monitoring stopped updating, so collection stopped. Choose Retry to start a new guarded attempt. Advice from this attempt is withheld.',
    'invalid-guard-target': 'The selected installation could not be validated. Choose Refresh library and select it again.',
    'invalid-target': 'Choose Refresh library and select the installation again. Your earlier result, if shown, is unchanged.',
}


class RequiredUnavailable(Exception):
    """A required prerequisite/positive was not exercised; never a passing skip."""


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def require_available(condition, message):
    if not condition:
        raise RequiredUnavailable(message)


def tool(name):
    result = shutil.which(name)
    require_available(result, f'Required development tool unavailable: {name}')
    return str(Path(result).absolute())


def bounded_run(argv, *, env=None, cwd=ROOT, timeout=SCENARIO_SECONDS):
    """Bound output/time and kill only our unreaped process group, including buses."""
    child = subprocess.Popen(argv, env=env, cwd=cwd, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, start_new_session=True,
                             close_fds=True)
    output = bytearray()
    deadline = time.monotonic() + timeout
    try:
        with selectors.DefaultSelector() as selector:
            selector.register(child.stdout, selectors.EVENT_READ)
            os.set_blocking(child.stdout.fileno(), False)
            while True:
                require(time.monotonic() < deadline, 'Owned subprocess deadline exceeded')
                for key, _ in selector.select(0.05):
                    chunk = os.read(key.fd, 8192)
                    if chunk:
                        output.extend(chunk)
                        require(len(output) <= MAX_OUTPUT, 'Owned subprocess output limit exceeded')
                    else:
                        selector.unregister(key.fileobj)
                ended = os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
                if ended is not None:
                    while True:
                        try:
                            chunk = os.read(child.stdout.fileno(), 8192)
                        except BlockingIOError:
                            break
                        if not chunk:
                            break
                        output.extend(chunk)
                        require(len(output) <= MAX_OUTPUT, 'Owned subprocess output limit exceeded')
                    break
    finally:
        # The leader has not been reaped, so its process group cannot be reused.
        try:
            os.killpg(child.pid, signal.SIGTERM)
            os.killpg(child.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        child.wait(timeout=5)
        child.stdout.close()
    return child.returncode, output.decode('utf-8', errors='replace')


def cargo_artifact(target, kind='bin'):
    """Resolve exact target metadata/artifact, including custom CARGO_TARGET_DIR."""
    cargo = tool('cargo')
    metadata = subprocess.run([cargo, 'metadata', '--locked', '--no-deps', '--format-version', '1'],
                              cwd=ROOT, capture_output=True, text=True, check=True, timeout=30)
    packages = json.loads(metadata.stdout)['packages']
    package = next(p for p in packages if Path(p['manifest_path']) == ROOT / 'Cargo.toml')
    matches = [t for t in package['targets'] if t['name'] == target and kind in t['kind']]
    require(len(matches) == 1, f'Missing required {kind} target: {target}')
    args = ([cargo, 'build', '--bin', target] if kind == 'bin'
            else [cargo, 'test', '--test', target, '--no-run'])
    code, output = bounded_run(args + ['--locked', '--features', 'desktop', '--message-format=json'],
                               timeout=600)
    require(code == 0, 'Native target build failed; run the corresponding Cargo command for diagnostics')
    executables = set()
    for line in output.splitlines():
        if not line.startswith('{'):
            continue
        record = json.loads(line)
        if (record.get('reason') == 'compiler-artifact' and record.get('package_id') == package['id']
                and record['target']['name'] == target and kind in record['target']['kind']
                and record.get('executable')):
            executables.add(record['executable'])
    require(len(executables) == 1, 'Missing or ambiguous Cargo executable artifact')
    return Path(executables.pop()).resolve()


def resolve_binary(supplied, suite):
    if supplied is not None:
        # No metadata/build/substitution on the installed/supplied-binary path.
        try:
            binary = Path(supplied).resolve(strict=True)
        except FileNotFoundError:
            raise RequiredUnavailable('Supplied binary unavailable') from None
        require_available(binary.is_file() and os.access(binary, os.X_OK), 'Supplied binary is not executable')
        return binary
    production = suite in ('tracer', 'lifecycle', 'guard', 'keyboard')
    return cargo_artifact('gsadvisor-desktop' if production else 'desktop_gui',
                          'bin' if production else 'test')


def host_wayland_socket():
    endpoint = Path(os.environ.get('WAYLAND_DISPLAY', 'wayland-0'))
    if not endpoint.is_absolute():
        runtime = Path(os.environ.get('XDG_RUNTIME_DIR', ''))
        require_available(runtime.is_absolute(), 'Host Wayland needs an absolute original XDG_RUNTIME_DIR')
        endpoint = runtime / endpoint
    try:
        info = endpoint.stat()
        require_available(stat.S_ISSOCK(info.st_mode) and info.st_uid == os.getuid(),
                          'Host Wayland needs a same-user UNIX socket')
        with socket.socket(socket.AF_UNIX) as connection:
            connection.settimeout(2)
            connection.connect(str(endpoint))
    except OSError:
        raise RequiredUnavailable('Host Wayland socket unavailable; supply a reachable pathname, not only an FD') from None
    return str(endpoint)


def preflight(backend, display):
    require_available(os.getuid() != 0 and os.geteuid() == os.getuid(), 'Run as an ordinary unprivileged host user')
    for package, floor in [('gtk4', '4.14'), ('libadwaita-1', '1.5')]:
        result = subprocess.run([tool('pkg-config'), '--atleast-version=' + floor, package], timeout=5)
        require_available(result.returncode == 0, 'Required native library floor unavailable')
    tool('dbus-run-session')
    for service in ('services/org.a11y.Bus.service',
                    'accessibility-services/org.a11y.atspi.Registry.service'):
        require_available((Path('/usr/share/dbus-1') / service).is_file(), 'AT-SPI bus/registry tooling unavailable')
    result = subprocess.run([str(PYTHON), '-I', '-c',
                             'import gi; gi.require_version("Atspi", "2.0"); from gi.repository import Atspi, Gio'],
                            capture_output=True, timeout=5)
    require_available(result.returncode == 0, 'Distro Python GI/Atspi unavailable (no objects were enumerated)')
    require_available(hasattr(os, 'pidfd_open') and hasattr(signal, 'pidfd_send_signal'),
                      'Owned worker pidfd tooling unavailable')
    if backend == 'x11':
        for name in ('Xvfb', 'xvfb-run', 'xauth'):
            tool(name)
        return None
    if display == 'headless':
        tool('kwin_wayland')
        return None
    return host_wayland_socket()


def fingerprint(root):
    entries = {}
    for path in [root, *sorted(root.rglob('*'))]:
        info = path.lstat()
        digest = None
        if path.is_file():
            with path.open('rb') as file:
                digest = hashlib.file_digest(file, 'sha256').hexdigest()
        entries[str(path.relative_to(root))] = (info.st_mode, info.st_size, info.st_mtime_ns,
                                               info.st_ctime_ns, digest)
    return entries


def fixture(sandbox):
    steam = sandbox / 'data/Steam'
    apps = steam / 'steamapps'
    game = apps / 'common/PRIVATE-INSTALL'
    game.mkdir(parents=True)
    (apps / 'libraryfolders.vdf').write_text('"libraryfolders" {}')
    (apps / 'appmanifest_900000001.acf').write_text(
        f'"AppState" {{ "appid" "900000001" "name" "{TITLE}" '
        '"installdir" "PRIVATE-INSTALL" "buildid" "100" }')
    account = steam / 'userdata/76561199999999999/config'
    account.mkdir(parents=True)
    (account / 'localconfig.vdf').write_text(
        '"UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { '
        '"900000001" { "LaunchOptions" "TOKEN=SYNTHETIC_SECRET_DO_NOT_EXPORT %command%" } } } } } }')
    (game / 'dxvk.conf').write_text('dxgi.maxFrameLatency = 2\nTOKEN=SYNTHETIC_SECRET_DO_NOT_EXPORT\n')
    pe = (ROOT / 'tests/fixtures/pe/pe64.bin').read_bytes()
    (game / 'synthetic.exe').write_bytes(pe)
    key = 'steam-native-900000001-' + hashlib.sha256(b'900000001' + os.fsencode(game)).hexdigest()[:12]
    return game, key, hashlib.sha256(pe).hexdigest()


class ReadWatch:
    """Observe only fixture file opens; selection must not start content collection."""
    def __init__(self, game=None, *, paths=None):
        libc = ctypes.CDLL(None, use_errno=True)
        self.fd = libc.inotify_init1(os.O_NONBLOCK | os.O_CLOEXEC)
        require_available(self.fd >= 0, 'Cannot observe fixture read boundary')
        self.watches = {}
        for path in (game.iterdir() if paths is None else paths):
            wd = libc.inotify_add_watch(self.fd, os.fsencode(path), 0x20)
            if wd < 0:
                self.close()
                raise RequiredUnavailable('Cannot watch synthetic content')
            self.watches[wd] = path

    def opened(self):
        try:
            events = os.read(self.fd, 65536)
        except BlockingIOError:
            return False
        offset, opened = 0, False
        while offset < len(events):
            require(len(events) - offset >= 16, 'Incomplete inotify evidence')
            wd, mask, _, size = struct.unpack_from('iIII', events, offset)
            require(not mask & 0x4000, 'Inotify observation overflow')
            require(wd in self.watches, 'Unowned inotify event')
            opened |= bool(mask & 0x20)
            offset += 16 + size
        require(offset == len(events), 'Invalid inotify evidence')
        return opened

    def close(self):
        os.close(self.fd)


def private_environment(sandbox, endpoint):
    env = {'PATH': '', 'LANG': 'C.UTF-8', 'GSETTINGS_BACKEND': 'memory', 'GSK_RENDERER': 'cairo',
           # Documented AT-SPI selection: a private bus has no systemd user manager.
           'ATSPI_DBUS_IMPLEMENTATION': 'dbus-daemon'}
    for name, directory in [('HOME', 'home'), ('XDG_CONFIG_HOME', 'config'),
                            ('XDG_DATA_HOME', 'data'), ('XDG_STATE_HOME', 'state'),
                            ('XDG_CACHE_HOME', 'cache'), ('XDG_RUNTIME_DIR', 'runtime')]:
        path = sandbox / directory
        path.mkdir(mode=0o700)
        env[name] = str(path)
    if endpoint:
        env['WAYLAND_DISPLAY'] = endpoint
    return env


def private_bus_config(sandbox):
    """Only activate accessibility, not desktop portals or user autostart services."""
    services = sandbox / 'runtime/services'
    services.mkdir(mode=0o700)
    (services / 'org.a11y.Bus.service').write_text(
        '[D-BUS Service]\nName=org.a11y.Bus\nExec=/usr/lib/at-spi-bus-launcher\n')
    config = sandbox / 'runtime/session.conf'
    config.write_text('<busconfig><type>session</type><auth>EXTERNAL</auth>'
                      f'<listen>unix:path={sandbox}/runtime/session-bus</listen>'
                      f'<servicedir>{services}</servicedir>'
                      '<policy context="default"><allow send_destination="*"/>'
                      '<allow receive_sender="*"/><allow own="*"/></policy></busconfig>')
    return config


@contextmanager
def headless_wayland():
    """Own a virtual compositor, private bus and HOME; never connect to the host display."""
    with tempfile.TemporaryDirectory(prefix='gsa-wayland-') as directory, tempfile.TemporaryFile() as log:
        sandbox = Path(directory)
        env = private_environment(sandbox, None)
        env.update(PATH='/usr/bin:/bin', QT_QPA_PLATFORM='offscreen', LIBGL_ALWAYS_SOFTWARE='1',
                   DBUS_SYSTEM_BUS_ADDRESS='unix:path=' + str(sandbox / 'runtime/no-system-bus'))
        endpoint = sandbox / 'runtime/wayland-test'
        argv = [tool('dbus-run-session'), '--dbus-daemon=' + tool('dbus-daemon'),
                '--config-file=' + str(private_bus_config(sandbox)), '--', tool('kwin_wayland'),
                '--virtual', '--socket', endpoint.name, '--width', '1280', '--height', '900',
                '--no-lockscreen', '--no-global-shortcuts', '--no-kactivities']
        child = subprocess.Popen(argv, env=env, cwd=sandbox, stdout=log, stderr=log,
                                 start_new_session=True, close_fds=True)
        try:
            deadline = time.monotonic() + STATE_SECONDS
            while True:
                # Leave the group leader unreaped until owned-group cleanup.
                ended = os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
                require_available(ended is None, 'Private virtual Wayland compositor exited')
                require_available(time.monotonic() < deadline, 'Private Wayland startup deadline exceeded')
                if endpoint.exists():
                    info = endpoint.stat()
                    require(stat.S_ISSOCK(info.st_mode) and info.st_uid == os.getuid(),
                            'Private Wayland endpoint must be an owned socket')
                    with socket.socket(socket.AF_UNIX) as connection:
                        connection.settimeout(1)
                        connection.connect(str(endpoint))
                    break
                time.sleep(0.05)
            yield str(endpoint)
        finally:
            # No host PID, socket, user bus or compositor configuration is used.
            try:
                os.killpg(child.pid, signal.SIGTERM)
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            child.wait(timeout=5)


def launch_case(binary, backend, case, endpoint, suite='tracer', *, diagnostics=None, wayland_display='host'):
    with (headless_wayland() if backend == 'wayland' and wayland_display == 'headless'
          else nullcontext(endpoint)) as endpoint, tempfile.TemporaryDirectory(prefix='gsa-desktop-') as directory:
        sandbox = Path(directory)
        env = private_environment(sandbox, endpoint)
        if diagnostics is not None:
            env.update(diagnostics.environment())
        env['TMPDIR'] = str(sandbox / 'runtime')
        script = diagnostics.entrypoint if diagnostics is not None else SCRIPT
        args = [tool('dbus-run-session'), '--dbus-daemon=' + tool('dbus-daemon'),
                '--config-file=' + str(private_bus_config(sandbox)), '--', str(PYTHON), str(script),
                '--internal', 'session', '--binary', str(binary), '--case', case,
                '--backend', backend, '--suite', suite, '--wayland-display', wayland_display]
        if backend == 'x11':
            # This wrapper alone gets utility PATH; the app/observer PATH is empty.
            env['PATH'] = '/usr/bin:/bin'
            args = [tool('xvfb-run'), '-a', '-s', '-screen 0 1280x900x24 -nolisten tcp', *args]
        code, output = bounded_run(args, env=env, cwd=sandbox)
        if diagnostics is not None:
            for diagnostic in diagnostics.forward(output, code):
                print(diagnostic, flush=True)
        for diagnostic in safe_confirmation_diagnostics(output):
            print(diagnostic, flush=True)
        if code != 0:
            # Preserve bounded failure locations even if a later case is interrupted
            # before unittest prints its end-of-suite failures. Never export raw logs.
            for diagnostic in safe_diagnostics(output).split('; '):
                if diagnostic.startswith('GSA_TEST_FAILURE='):
                    print(diagnostic, flush=True)
        if code == 2 and any(line.startswith('GSA_TEST_FAILURE=RequiredUnavailable;')
                             for line in safe_diagnostics(output).split('; ')):
            raise RequiredUnavailable(f'{case}: required native evidence unavailable')
        require(code == 0, f'{case} failed (exit {code}): {safe_diagnostics(output)}')
        records = [json.loads(line.removeprefix('GSA_TEST_RESULT=')) for line in output.splitlines()
                   if line.startswith('GSA_TEST_RESULT=')]
        require(len(records) == 1, f'{case}: missing non-vacuous result')
        result = records[0]
        require(result['failed'] == 0, f'{case}: native assertions failed')
        require_available(result['unavailable'] == 0, f'{case}: required case unavailable')
        require(result['exercised'] > 0 and result['failed'] == result['unavailable'] == 0,
                f'{case}: required case did not pass')
        require(result['actual'] == ('unavailable' if case == 'strict-wayland-unavailable' else backend),
                f'{case}: actual GDK backend mismatch')
        print(json.dumps(result, sort_keys=True), flush=True)


def failure_diagnostic(error):
    """Fixed kinds and driver line numbers only: no payload, paths or locals."""
    kind = type(error).__name__
    if kind not in FAILURE_KINDS:
        kind = 'Exception'
    lines = []
    trace = error.__traceback__
    while trace is not None:
        if trace.tb_frame.f_code.co_filename == str(SCRIPT):
            lines.append(str(trace.tb_lineno))
        trace = trace.tb_next
    detail = ''
    glib = sys.modules.get('gi.repository.GLib')
    if glib is not None and isinstance(error, glib.Error):
        kind = 'GLibError'
        domain = error.domain if error.domain in ERROR_DOMAINS else 'other'
        code = error.code if type(error.code) is int and 0 <= error.code <= 65535 else 65535
        detail = f';domain={domain};code={code}'
    return f'GSA_TEST_FAILURE={kind};driver_lines={",".join(lines[-6:]) or "none"}{detail}'


def safe_diagnostics(output):
    # Even a prefixed line must not echo GTK errors, paths, buses or payloads.
    pattern = (r'GSA_TEST_FAILURE=(?:' + '|'.join(FAILURE_KINDS)
               + r');driver_lines=(?:none|[0-9]{1,6}(?:,[0-9]{1,6}){0,5})'
               + r'(?:;domain=(?:' + '|'.join(ERROR_DOMAINS) + r');code=[0-9]{1,5})?')
    records = [line for line in output.splitlines() if re.fullmatch(pattern, line)]
    return '; '.join(records[-4:]) or 'no accepted evidence'


def session(args, *, diagnostics=None):
    """Only entered under our new dbus-run-session, before importing Atspi."""
    import gi
    gi.require_version('Gio', '2.0')
    from gi.repository import Gio, GLib
    require_available(bool(os.environ.get('DBUS_SESSION_BUS_ADDRESS')), 'Private session bus missing')
    try:
        bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        reply = bus.call_sync('org.a11y.Bus', '/org/a11y/bus', 'org.a11y.Bus', 'GetAddress',
                              None, None, Gio.DBusCallFlags.NONE, 15000, None)
    except GLib.Error as error:
        print(failure_diagnostic(error), flush=True)
        raise RequiredUnavailable('Private accessibility bus unavailable') from None
    address = reply.unpack()[0]
    require_available(bool(address), 'Private accessibility bus missing')
    env = dict(os.environ)
    env.update(PATH='', AT_SPI_BUS_ADDRESS=address, GTK_A11Y='atspi')
    env.pop('GDK_BACKEND', None)
    if args.case in ('strict-wayland', 'strict-wayland-unavailable'):
        env['GDK_BACKEND'] = 'wayland'
    elif args.case == 'explicit-x11':
        env['GDK_BACKEND'] = 'x11'
    elif args.suite in ('lifecycle', 'guard', 'keyboard'):
        env['GDK_BACKEND'] = args.backend
    if args.backend == 'x11':
        env.pop('WAYLAND_DISPLAY', None)
        env.pop('WAYLAND_SOCKET', None)
        if args.suite == 'keyboard':
            require(Path(env.get('XAUTHORITY', '')).is_relative_to(Path.cwd() / 'runtime'),
                    'Keyboard input requires the private Xvfb authority')
            env['GSA_KEYBOARD_DISPLAY'] = env['DISPLAY']
    else:
        env.pop('DISPLAY', None)
        env.pop('XAUTHORITY', None)
    script = diagnostics.entrypoint if diagnostics is not None else SCRIPT
    argv = [str(PYTHON), str(script), '--internal', 'observer', '--binary', args.binary,
            '--backend', args.backend, '--case', args.case, '--suite', args.suite,
            '--wayland-display', args.wayland_display]
    code, output = bounded_run(argv, env=env, cwd=Path.cwd(), timeout=110)
    print(output, end='', flush=True)
    return code


class ConfirmationTrace:
    """Test-driver diagnostics only; never retain labels, nodes or error payloads."""
    FLAGS = ('assessment_heading', 'discovery_heading', 'cancel', 'failed_heading', 'frame_active',
             *(prefix + '_' + flag for prefix in ('assessment_keep', 'discovery_keep', 'quit')
               for flag in ('present', 'button', 'click', 'sensitive')))

    def __init__(self):
        self.snapshots = dict(complete=0, incomplete=0, failed=0)
        self.snapshot_buckets = [0] * 4
        self.complete_flags = dict.fromkeys(self.FLAGS, False)
        self.partial_flags = dict(self.complete_flags)
        self.seen_flags = dict(self.complete_flags)
        self.predicates, self.ready, self.wait_bucket = 0, False, 0

    @staticmethod
    def bucket(seconds):
        return sum(seconds >= bound for bound in (.05, .25, 1))

    def begin(self):
        self.started = time.monotonic()
        self.flags = dict.fromkeys(self.FLAGS, False)

    def node(self, api, node, name, role):
        flag = {'Quit during assessment?': 'assessment_heading',
                'Quit during discovery?': 'discovery_heading', 'Cancel': 'cancel',
                'Assessment failed': 'failed_heading'}.get(name)
        if flag:
            self.flags[flag] = True
        if role == api.Role.FRAME:
            self.flags['frame_active'] |= bool(node.get_state_set().contains(api.StateType.ACTIVE))
        prefix = {'Keep assessing': 'assessment_keep', 'Keep discovering': 'discovery_keep',
                  'Quit application': 'quit'}.get(name)
        if prefix is None:
            return
        self.flags[prefix + '_present'] = True
        if role != api.Role.PUSH_BUTTON:
            return
        self.flags[prefix + '_button'] = True
        self.flags[prefix + '_sensitive'] |= bool(node.get_state_set().contains(api.StateType.SENSITIVE))
        action = node.get_action_iface()
        if action is not None:
            count = action.get_n_actions()
            require(0 <= count <= 32, 'Native action count bound exceeded')
            self.flags[prefix + '_click'] |= any(action.get_action_name(i) == 'click' for i in range(count))

    def end(self, outcome):
        self.snapshots[outcome] += 1
        self.snapshot_buckets[self.bucket(time.monotonic() - self.started)] += 1
        for flag, value in self.flags.items():
            self.seen_flags[flag] |= value
        if outcome == 'complete':
            self.complete_flags = dict(self.flags)
        else:
            self.partial_flags = dict(self.flags)

    def record(self):
        return {key: getattr(self, key) for key in (
            'snapshots', 'snapshot_buckets', 'complete_flags', 'partial_flags', 'seen_flags',
            'predicates', 'ready', 'wait_bucket')}


def safe_confirmation_diagnostics(output):
    """Strict transport schema: a forged prefix cannot carry arbitrary payloads."""
    accepted = []
    template = ConfirmationTrace().record()
    def valid(value, expected):
        if type(value) is not type(expected):
            return False
        if isinstance(expected, dict):
            return value.keys() == expected.keys() and all(valid(value[k], v) for k, v in expected.items())
        if isinstance(expected, list):
            return len(value) == len(expected) and all(valid(v, e) for v, e in zip(value, expected))
        return isinstance(value, bool) or 0 <= value <= 1_000_000
    for line in output.splitlines():
        if not line.startswith('GSA_CONFIRM_TRACE=') or len(line) > 4096:
            continue
        try:
            record = json.loads(line.removeprefix('GSA_CONFIRM_TRACE='))
        except ValueError:
            continue
        if valid(record, template) and record['wait_bucket'] <= 3:
            accepted.append('GSA_CONFIRM_TRACE=' + json.dumps(record, sort_keys=True))
    return accepted[-2:]


class Observer:
    def __init__(self, pid):
        import gi
        gi.require_version('Atspi', '2.0')
        from gi.repository import Atspi, GLib
        self.api = Atspi
        self.api_error = GLib.Error
        Atspi.set_timeout(800, 15000)
        self.pid = pid
        self.confirmation_trace = None
        self.counts = dict(nodes=0, names=0, descriptions=0, nonempty_names=0, nonempty_descriptions=0)

    def snapshot(self, deadline):
        # AT-SPI count/child calls are not an atomic tree read. A detached child
        # may be None without raising an API error. Discard the WHOLE incomplete
        # sample, never satisfy a predicate with partial rows or retry an action.
        # A confirmed DEFUNCT owned widget also invalidates the whole sample.
        # Keep the caller's deadline; other API exceptions still propagate.
        while time.monotonic() < deadline:
            trace = getattr(self, 'confirmation_trace', None)
            if trace is not None:
                trace.begin()
            outcome = 'failed'
            try:
                rows = self._snapshot(deadline)
                outcome = 'incomplete' if rows is None else 'complete'
            finally:
                if trace is not None:
                    trace.end(outcome)
            if rows is not None:
                return rows
            time.sleep(0.05)
        raise AssertionError('Accessibility observation deadline exceeded')

    def _snapshot(self, deadline):
        desktop = self.api.get_desktop(0)
        require(desktop is not None, 'Private accessibility desktop unavailable')
        desktop.clear_cache()
        roots = []
        count = desktop.get_child_count()
        require(0 <= count <= MAX_NODES, 'Private accessibility root bound exceeded')
        for index in range(count):
            require(time.monotonic() < deadline, 'Accessibility observation deadline exceeded')
            root = desktop.get_child_at_index(index)
            if root is None:
                return None
            # Reject foreign application roots BEFORE any value reads or traversal.
            require(root.get_process_id() == self.pid, 'Unexpected application on private accessibility bus')
            roots.append(root)
        seen, result = set(), []
        while roots:
            require(time.monotonic() < deadline, 'Accessibility observation deadline exceeded')
            node = roots.pop()
            if node is None:
                return None
            if node in seen:
                continue
            seen.add(node)
            require(len(seen) <= MAX_NODES, 'Accessibility node bound exceeded')
            node.clear_cache()
            require(node.get_process_id() == self.pid, 'Unowned accessible node')
            if self.is_defunct(node):
                return None
            try:
                name, description = node.get_name(), node.get_description()
                require(isinstance(name, str) and isinstance(description, str), 'Missing accessible value reads')
                require(not any(marker in name or marker in description for marker in PRIVATE),
                        'Private sentinel found in accessible values')
                self.counts['nodes'] += 1
                self.counts['names'] += 1
                self.counts['descriptions'] += 1
                self.counts['nonempty_names'] += bool(name)
                self.counts['nonempty_descriptions'] += bool(description)
                result.append((node, name, description, node.get_role()))
                trace = getattr(self, 'confirmation_trace', None)
                if trace is not None:
                    trace.node(self.api, node, name, result[-1][3])
                children = node.get_child_count()
                if children < 0 and self.is_defunct(node):
                    return None
                require(0 <= children <= MAX_NODES - len(seen), 'Accessibility child bound exceeded')
                roots.extend(node.get_child_at_index(i) for i in range(children))
            except self.api_error:
                # Ownership was checked before reading values. Only an explicit
                # destroyed-widget state permits a fresh observation; never
                # accept these partial rows, extend a deadline or retry actions.
                if self.is_defunct(node):
                    return None
                raise
        return result

    def is_defunct(self, node):
        states = node.get_state_set()
        return states is not None and states.contains(self.api.StateType.DEFUNCT) is True

    def wait(self, predicate, label, *, required_positive=False):
        started = time.monotonic()
        deadline = started + STATE_SECONDS
        trace = getattr(self, 'confirmation_trace', None)
        try:
            while time.monotonic() < deadline:
                rows = self.snapshot(deadline)
                ready = predicate(rows)
                if trace is not None:
                    trace.predicates += 1
                    trace.ready = bool(ready)
                if ready:
                    return rows
                time.sleep(0.05)
        finally:
            if trace is not None:
                trace.wait_bucket = trace.bucket(time.monotonic() - started)
        error = RequiredUnavailable if required_positive else AssertionError
        raise error('Required native state absent: ' + label)

    def wait_removed(self, parent, branch, *, deadline=None):
        """Observe a known branch leave its pre-existing, owned parent.

        Do not walk the departing branch: its descendants may lose their backing
        widgets between two RPCs. Errors still fail, and holes discard the sample.
        """
        if deadline is None:
            deadline = time.monotonic() + STATE_SECONDS
        while time.monotonic() < deadline:
            parent.clear_cache()
            require(parent.get_process_id() == self.pid, 'Unowned dismissal parent')
            count = parent.get_child_count()
            require(0 <= count <= MAX_NODES, 'Dismissal child bound exceeded')
            children = []
            for index in range(count):
                require(time.monotonic() < deadline, 'Dismissal observation deadline exceeded')
                child = parent.get_child_at_index(index)
                if child is None:
                    break
                require(child.get_process_id() == self.pid, 'Unowned dismissal child')
                children.append(child)
            else:
                if branch not in children:
                    return
            time.sleep(0.05)
        raise AssertionError('Confirmed dialog branch did not leave its parent')

    def activate(self, rows, name, roles, action_names=('click',)):
        # Labels may share a control's name and even expose unrelated text actions.
        # Resolve the real actionable control by role AND supported action name;
        # never invoke action 0 on an arbitrary title label or assume rows have Action.
        matches = []
        for node, text, _, role in rows:
            if text != name or role not in roles:
                continue
            action = node.get_action_iface()
            if action is None:
                continue
            count = action.get_n_actions()
            require(0 <= count <= 32, 'Native action count bound exceeded')
            for index in range(count):
                if action.get_action_name(index) in action_names:
                    matches.append((action, index))
        require(len(matches) == 1, 'Missing or ambiguous native action: ' + name)
        action, index = matches[0]
        require(action.do_action(index), 'Native action was rejected')


def process_identity(pid):
    """Read only a known owned PID; never enumerate unrelated process content."""
    try:
        with Path(f'/proc/{pid}/stat').open('rb') as file:
            data = file.read(65537)
        require(len(data) <= 65536, 'Owned stat exceeds bound')
        fields = data[data.rindex(b')') + 2:].split()
        return dict(state=fields[0], parent=int(fields[1]), group=int(fields[2]), start=int(fields[19]))
    except (FileNotFoundError, ProcessLookupError):
        return None


class OwnedWorker:
    """A proven self-reexec child and pidfd: signals cannot target a reused PID."""
    def __init__(self, pid, identity):
        self.pid, self.identity = pid, identity
        self.fd = os.pidfd_open(pid)
        require(self.same_process(), 'Worker changed while opening pidfd')

    def same_process(self):
        current = process_identity(self.pid)
        return current if current and current['start'] == self.identity['start'] else None

    def live(self):
        current = self.same_process()
        return bool(current and current['state'] != b'Z')

    def send(self, sig):
        require(self.live(), 'Owned worker is no longer alive')
        signal.pidfd_send_signal(self.fd, sig)

    def wait_dead(self, *, parent_alive):
        deadline = time.monotonic() + 3
        while time.monotonic() < deadline:
            current = self.same_process()
            if current is None:
                return
            if not parent_alive and current['state'] == b'Z':
                # This observer is an explicit subreaper, not the exiting app.
                os.waitpid(self.pid, 0)
                return
            time.sleep(0.005)
        raise AssertionError('Owned worker not dead/reaped within deadline')

    def close(self):
        try:
            if self.live():
                signal.pidfd_send_signal(self.fd, signal.SIGKILL)
            self.wait_dead(parent_alive=False)
        finally:
            os.close(self.fd)


def wait_worker(child, binary):
    """Only inspect children advertised by this application's own task tree."""
    parent = process_identity(child.pid)
    require(parent is not None, 'Application exited before worker observation')
    deadline = time.monotonic() + STATE_SECONDS
    while time.monotonic() < deadline and child.poll() is None:
        tasks = list(Path(f'/proc/{child.pid}/task').iterdir())
        require(len(tasks) <= 256, 'Application task bound exceeded')
        pids = set()
        for task in tasks:
            try:
                data = (task / 'children').read_bytes()
            except (FileNotFoundError, ProcessLookupError):
                continue
            require(len(data) <= 65536, 'Owned child list bound exceeded')
            pids.update(int(pid) for pid in data.split())
        require(len(pids) <= 32, 'Owned child count bound exceeded')
        for pid in pids:
            current = process_identity(pid)
            if not current or current['state'] == b'Z':
                continue
            try:
                with Path(f'/proc/{pid}/cmdline').open('rb') as file:
                    command = file.read(65537)
                require(len(command) <= 65536, 'Inspection argv bound exceeded')
                after = process_identity(pid)
                if not after or after['state'] == b'Z':
                    continue
                require(current['start'] == after['start'], 'Inspection identity changed during argv read')
                require(current['parent'] == after['parent'] == child.pid, 'Inspection parent ownership mismatch')
                require(current['group'] in (parent['group'], pid)
                        and after['group'] in (parent['group'], pid), 'Unexpected fork process group')
                if any(
                    command == os.fsencode(cand) + b'\x00--text\x00'
                    and os.path.exists(cand)
                    and os.path.samefile(f'/proc/{pid}/exe', cand)
                    for cand in ('/usr/bin/vulkaninfo', '/usr/local/bin/vulkaninfo')
                ):
                    continue
                require(Path(f'/proc/{pid}/exe').samefile(binary), 'Inspection executable mismatch')
                if not command:
                    # exec can expose zero argument bytes while installing the new
                    # image. Only this identity-bracketed owned phase is pending;
                    # it establishes neither worker argv nor hardening/pidfd ownership.
                    require(after['group'] == pid, 'Unexpected exec process group')
                    continue
                require(command.endswith(b'\0'), 'Incomplete inspection argv')
                argv = command.removesuffix(b'\0').split(b'\0')
                if argv == [os.fsencode(binary)]:
                    # procfs exposes the known fork image before Command execs the
                    # worker. It is not yet eligible for pidfd handoff or signals.
                    continue
                expected = [os.fsencode(binary), WORKER_FLAG, str(child.pid).encode(), str(parent['start']).encode()]
                require(argv == expected, 'Unexpected application child')
                require(after['group'] == pid,
                        'Inspection parent/process-group ownership mismatch')
                # Wait until real hardening was installed, not merely fork/exec.
                hardened = b'NoNewPrivs:\t1' in Path(f'/proc/{pid}/status').read_bytes()
                if hardened:
                    return OwnedWorker(pid, after)
            except (FileNotFoundError, ProcessLookupError):
                continue
        time.sleep(0.002)
    raise RequiredUnavailable('Required active production worker unavailable')


def stop_worker(child, binary):
    worker = wait_worker(child, binary)
    try:
        worker.send(signal.SIGSTOP)
        deadline = time.monotonic() + 1
        while time.monotonic() < deadline:
            current = worker.same_process()
            if current and current['state'] == b'T':
                return worker
            time.sleep(0.002)
        raise AssertionError('Owned worker stop not observed')
    except BaseException:
        worker.close()
        raise


def terminate_owned(child):
    if child.poll() is None:
        child.kill()
    child.wait(timeout=5)


def button_rows(observer, name):
    # Action delivery is asynchronous. Presence alone can still be the insensitive
    # pre-selection Assess; wait for the native sensitive state before invoking it.
    return observer.wait(lambda rows: any(text == name and role == observer.api.Role.PUSH_BUTTON
                                         and node.get_state_set().contains(observer.api.StateType.SENSITIVE)
                                         for node, text, _, role in rows), name)


def click(observer, name):
    observer.activate(button_rows(observer, name), name, (observer.api.Role.PUSH_BUTTON,))


def guard_outcome_rows(observer, heading, reason):
    def ready(rows):
        names = {name for _, name, _, _ in rows}
        return heading in names and bool(names.intersection(GUARD_RECOVERY.values()))
    # Native heading publication can precede the explanation. Observe any complete
    # actual reason, then assert the required one; never wait for a wrong reason to
    # become the preferred reason or accept an arbitrary blocked state.
    rows = observer.wait(ready, heading + ' and recovery')
    require(any(name == GUARD_RECOVERY[reason] for _, name, _, _ in rows),
            'Guard outcome must retain its exact expected recovery')
    return rows


def no_later_opens(watch, seconds=0.3):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        require(not watch.opened(), 'Later guarded selection opened')
        time.sleep(0.01)


def retry_completed(observer, watch, key):
    rows = button_rows(observer, 'Retry')
    require(any(name == 'Retry' and description == f'Retry assessment for {TITLE}, installation {key}'
                for _, name, description, _ in rows), 'Retry lost the selected installation')
    observer.activate(rows, 'Retry', (observer.api.Role.PUSH_BUTTON,))
    rows = observer.wait(lambda rs: any(name == 'Partial result' for _, name, _, _ in rs),
                        'successful explicit retry')
    require(any(name == 'Partial result' for _, name, _, _ in rows), 'Retry did not recover')
    require(watch.opened(), 'Explicit retry did not collect fresh evidence')
    rows = open_collection_details(
        observer, rows,
        lambda rs: any(re.fullmatch(r'Attempt 2 · Started \d{2}:\d{2}:\d{2} · Duration \d{2,}:\d{2}(?::\d{2})?', name)
                       for _, name, _, _ in rs)
        and any(name == 'Guard: Monitoring completed' for _, name, _, _ in rs),
        'fresh retry result with completed monitoring')
    close_collection_details(observer, rows)


def confirm(observer, discovery=False, *, request=None):
    before = button_rows(observer, 'Close')
    if request is None:
        observer.activate(before, 'Close', (observer.api.Role.PUSH_BUTTON,))
    else:
        request()
    heading = 'Quit during discovery?' if discovery else 'Quit during assessment?'
    keep = 'Keep discovering' if discovery else 'Keep assessing'
    def ready(rows):
        names = {name for _, name, _, _ in rows}
        buttons = {name for _, name, _, role in rows if role == observer.api.Role.PUSH_BUTTON}
        return (bool(names & {'Quit during discovery?', 'Quit during assessment?'})
                and 'Quit application' in buttons
                and bool(buttons & {'Keep discovering', 'Keep assessing'}))
    # A heading can be exported before its actions during native presentation.
    # Wait for both controls, then still assert the exact operation and no Cancel.
    trace = ConfirmationTrace()
    observer.confirmation_trace = trace
    try:
        rows = observer.wait(ready, 'quit confirmation and responses')
    finally:
        observer.confirmation_trace = None
        print('GSA_CONFIRM_TRACE=' + json.dumps(trace.record(), sort_keys=True), flush=True)
    names = [name for _, name, _, _ in rows]
    require(heading in names, 'Close confirmation must describe the actual active operation')
    require(keep in names and 'Quit application' in names and 'Cancel' not in names,
            'Incorrect close responses')
    dialogs = [node for node, name, _, role in rows
               if name == heading and role == observer.api.Role.ALERT]
    require(len(dialogs) == 1, 'Missing or ambiguous native alert')
    baseline = {node for node, *_ in before}
    branch = dialogs[0]
    for _ in range(32):
        parent = branch.get_parent()
        require(parent is not None and parent.get_process_id() == observer.pid,
                'Dialog has no owned ancestor')
        if parent in baseline:
            return keep, parent, branch
        branch = parent
    raise AssertionError('Dialog ancestor bound exceeded')


def keep_working(observer, confirmation):
    keep, parent, branch = confirmation
    click(observer, keep)
    observer.wait_removed(parent, branch)


def open_collection_details(observer, rows, ready, label):
    """Open the workspace status strip's Details dialog and wait for `ready`."""
    observer.activate(rows, 'Details', (observer.api.Role.PUSH_BUTTON,))
    return observer.wait(lambda rs: any(name == 'Collection details' and role == observer.api.Role.DIALOG
                                        for _, name, _, role in rs) and ready(rs), label)


def close_collection_details(observer, rows):
    """Close only the Collection details dialog; the window has its own Close button."""
    dialogs = [node for node, name, _, role in rows
               if name == 'Collection details' and role == observer.api.Role.DIALOG]
    require(len(dialogs) == 1, 'Missing or ambiguous Collection details dialog')
    dialog = dialogs[0]

    def inside(node):
        for _ in range(32):
            node = node.get_parent()
            if node is None:
                return False
            if node == dialog:
                return True
        return False

    closes = [node for node, name, _, role in rows
              if name == 'Close' and role == observer.api.Role.PUSH_BUTTON and inside(node)]
    require(len(closes) == 1, 'Missing or ambiguous Collection details close button')
    action = closes[0].get_action_iface()
    require(action is not None, 'Collection details close button has no action')
    count = action.get_n_actions()
    require(0 <= count <= 32, 'Native action count bound exceeded')
    indexes = [i for i in range(count) if action.get_action_name(i) == 'click']
    require(len(indexes) == 1, 'Collection details close button has no click action')
    parent = dialog.get_parent()
    require(parent is not None and parent.get_process_id() == observer.pid,
            'Collection details dialog has no owned ancestor')
    require(action.do_action(indexes[0]), 'Native action was rejected')
    observer.wait_removed(parent, dialog)
    return observer.wait(lambda rs: any(name == 'Appearance' for _, name, _, _ in rs),
                         'return from collection details')


def dismiss_details(observer, before, rows, *, request=None):
    """Wait outside the closing dialog rather than traversing disposed children."""
    controls = [node for node, name, _, role in rows
                if name == 'Close details' and role == observer.api.Role.PUSH_BUTTON]
    require(len(controls) == 1, 'Missing or ambiguous details close button')
    baseline = {node for node, *_ in before}
    branch = controls[0]
    for _ in range(32):
        parent = branch.get_parent()
        require(parent is not None and parent.get_process_id() == observer.pid,
                'Details dialog has no owned ancestor')
        if parent in baseline:
            if request is None:
                observer.activate(rows, 'Close details', (observer.api.Role.PUSH_BUTTON,))
            else:
                request()
            observer.wait_removed(parent, branch)
            return observer.wait(lambda rs: any(name == 'Appearance' for _, name, _, _ in rs),
                                 'return from evidence details')
        branch = parent
    raise AssertionError('Details dialog ancestor bound exceeded')


def refresh_library(observer, rows, initial_generation):
    """Wait outside disposable coverage until this explicit refresh has completed."""
    generations = [node for node, name, _, role in rows
                   if name in initial_generation and role != observer.api.Role.LIST_ITEM]
    controls = [node for node, name, _, role in rows
                if name == 'Refresh library' and role == observer.api.Role.PUSH_BUTTON]
    require(len(generations) == len(controls) == 1, 'Missing or ambiguous refresh baseline')
    generation, control = generations[0], controls[0]
    require(generation.get_process_id() == control.get_process_id() == observer.pid,
            'Unowned refresh baseline')
    known = {node for node, *_ in rows}
    parent = generation.get_parent()
    require(parent is not None and parent in known
            and parent.get_process_id() == observer.pid, 'Unowned refresh parent')
    branch = generation
    coverage_owners = {
        node.get_parent() for node, name, _, role in rows
        if name == 'Discovery coverage' and role == observer.api.Role.HEADING
        and node.get_parent() in known
    }
    if coverage_owners and parent not in coverage_owners:
        cur = parent
        for _ in range(10):
            nxt = cur.get_parent()
            if nxt is None or nxt not in known or nxt.get_process_id() != observer.pid:
                break
            if nxt in coverage_owners:
                branch = cur
                parent = nxt
                break
            cur = nxt
    deadline = time.monotonic() + STATE_SECONDS
    observer.activate(rows, 'Refresh library', (observer.api.Role.PUSH_BUTTON,))
    observer.wait_removed(parent, branch, deadline=deadline)
    # submit makes this stable control insensitive BEFORE replacing old coverage;
    # terminal drain renders all new coverage BEFORE making it sensitive again.
    # Positive old-child removal prevents accepting the pre-action sensitive state.
    # Never catch API errors or query the disposed generation/its descendants.
    while time.monotonic() < deadline:
        control.clear_cache()
        require(control.get_process_id() == observer.pid, 'Unowned refresh control')
        if control.get_state_set().contains(observer.api.StateType.SENSITIVE):
            current = observer.snapshot(deadline)
            names = [name for _, name, _, role in current
                     if name.startswith('Discovery result ') and role != observer.api.Role.LIST_ITEM]
            if (len(names) == 1 and re.fullmatch(r'Discovery result [0-9]+', names[0])
                    and names[0] not in initial_generation):
                return current
        time.sleep(0.05)
    raise AssertionError('Refreshed discovery generation absent before deadline')


def application_diagnostics(log, sandbox, backend):
    log.seek(0, os.SEEK_END)
    require(log.tell() <= MAX_OUTPUT, 'Application diagnostic output limit exceeded')
    log.seek(0)
    output = log.read(MAX_OUTPUT + 1).decode('utf-8', errors='replace')
    require(not any(marker in output for marker in (*PRIVATE, str(sandbox))),
            'Private value in application diagnostics')
    require([line for line in output.splitlines() if line.startswith('GSA_DISPLAY_BACKEND=')]
            == [f'GSA_DISPLAY_BACKEND={backend}'], 'Missing/mismatched actual backend evidence')


def observe_boundary(args, *, diagnostics=None):
    """Real production process scenarios, never a substitute collector or worker."""
    sandbox = Path.cwd()
    # Adopt only this observer's orphaned descendants so exit cleanup is measurable.
    require_available(ctypes.CDLL(None, use_errno=True).prctl(36, 1, 0, 0, 0) == 0,
                      'Owned child subreaper unavailable')
    game, key, _ = fixture(sandbox)
    case = args.case
    active_worker = case in ('assessment-keep', 'assessment-quit', 'assessment-terminate',
                             'worker-failure-quit', 'startup-abort', 'keyboard-keep')
    if active_worker:
        with (game / 'synthetic.exe').open('ab') as file:
            file.truncate(96 * 1024 * 1024)
        (game / 'libxess.dll').write_bytes((ROOT / 'tests/fixtures/pe/pe64.bin').read_bytes())
    if case in ('target-running', 'hostile-desktop', 'hostile-worker'):
        basename = {'target-running': 'synthetic-game.exe',
                    'hostile-desktop': 'gsadvisor-desktop',
                    'hostile-worker': 'gsadvisor-desktop-worker'}[case]
        helper_path = game / basename
        shutil.copyfile('/usr/bin/sleep', helper_path)
        helper_path.chmod(0o700)
    protected = [sandbox / 'data', sandbox / 'config', sandbox / 'state']
    before = [fingerprint(path) for path in protected]
    watch = ReadWatch(paths=[game / 'dxvk.conf', game / 'synthetic.exe'])
    later = ReadWatch(paths=[game / 'libxess.dll']) if active_worker else None
    child = worker = helper = None
    announcements = None
    observed_worker = worker_failed = kept = retried = 0
    # Exit the diagnostic owner AFTER ordinary process/worker cleanup, but BEFORE
    # disposing its sink. A collector must never join outside this log lifetime.
    with tempfile.TemporaryFile() as log, (
        diagnostics.capture(args, sandbox, log) if diagnostics is not None else nullcontext(None)
    ) as capture:
        try:
            if capture is None:
                child = subprocess.Popen([args.binary], env=dict(os.environ), cwd=sandbox,
                                         stdout=log, stderr=log, close_fds=True)
                observer = Observer(child.pid)
            else:
                child = capture.launch()
                observer = capture.observer()
            identity = f'{TITLE} · Steam (native launcher) · {key}'
            rows = button_rows(observer, identity)
            if case == 'keyboard-keep':
                announcements = Announcements(observer, rows)
            require(not watch.opened(), 'Discovery opened game content')
            if case == 'idle-close':
                click(observer, 'Close')
                require(child.wait(timeout=5) == 0, 'Idle close failed')
            else:
                click(observer, identity)
                button_rows(observer, 'Assess')
                if case in ('target-running', 'hostile-desktop', 'hostile-worker'):
                    # Known inert helper; never an inspected game/library executed by the app.
                    helper = subprocess.Popen([str(helper_path), '60'],
                                              env={'PATH': ''}, cwd=game, close_fds=True)
                    require(helper.poll() is None, 'Synthetic target unavailable')
                elif case == 'visibility-incomplete':
                    # Exceed the real guard's per-process argv bound with one owned helper.
                    helper = subprocess.Popen([str(PYTHON), '-I', '-c', 'import time; time.sleep(60)',
                                               *(['synthetic'] * 1025)], env={'PATH': ''},
                                              cwd=sandbox, close_fds=True)
                    require(helper.poll() is None, 'Synthetic visibility helper unavailable')
                elif case == 'invalid-target':
                    # Intentional fixture change BEFORE the invariant snapshot, not an app write.
                    game.rename(game.with_name('removed-installation'))
                    before = [fingerprint(path) for path in protected]
                    watch.opened()  # fingerprint reads are test-owned, not collection evidence
                click(observer, 'Assess')
                if active_worker:
                    worker = stop_worker(child, args.binary)
                    if capture is not None:
                        capture.worker = worker
                    observed_worker = 1
                    require(watch.opened(), 'Worker observed without admitted content read')
                    require(not later.opened(), 'Later selection already opened before boundary')
                if case == 'keyboard-keep':
                    keys = Keyboard(observer)
                    observer.wait(lambda rs: any(name.startswith('Elapsed ') and name != 'Elapsed 00:00'
                                                for _, name, _, _ in rs),
                                  'active assessment clock tick')
                    keys.tab_to('Library')
                    for dismissal in ('Escape', 'Return'):
                        _, parent, branch = confirm(observer, request=lambda: keys.press('q', control=True))
                        keys.wait_focus('Keep assessing')
                        keys.press('q', control=True)
                        rows = keys.wait_focus('Keep assessing')
                        require(sum(role == observer.api.Role.ALERT for _, _, _, role in rows) == 1,
                                'Repeated Ctrl+Q stacked quit dialogs')
                        keys.press(dismissal)
                        observer.wait_removed(parent, branch)
                        keys.wait_focus('Library')
                        require(child.poll() is None and worker.live(), 'Safe keyboard dismissal ended active work')
                    require(announcements.drain() == [f'Starting assessment for {TITLE}.'],
                            'Timer or quit dismissal repeated the start announcement')
                    worker.send(signal.SIGCONT)
                    observer.wait(lambda rs: any(name == 'Partial result' for _, name, _, _ in rs),
                                  'keyboard-kept assessment delivery')
                    worker.wait_dead(parent_alive=True)
                    kept = 1
                    observer.wait(lambda _: announcements.completed(), 'kept assessment announcement')
                    announcements.close()
                    announcements = None
                    keys.press('q', control=True)
                    require(child.wait(timeout=5) == 0, 'Idle keyboard close after keep failed')
                elif case == 'assessment-keep':
                    keep_working(observer, confirm(observer))
                    require(child.poll() is None and worker.live(), 'Keep detached or ended active work')
                    worker.send(signal.SIGCONT)
                    observer.wait(lambda rs: any(name == 'Partial result' for _, name, _, _ in rs),
                                  'kept assessment terminal delivery')
                    worker.wait_dead(parent_alive=True)
                    kept = 1
                    click(observer, 'Close')
                    require(child.wait(timeout=5) == 0, 'Idle close after keep failed')
                elif case in ('assessment-quit', 'worker-failure-quit'):
                    confirm(observer)
                    require(worker.live(), 'No active worker at close confirmation')
                    if case == 'worker-failure-quit':
                        worker.send(signal.SIGKILL)
                        worker.wait_dead(parent_alive=True)
                        worker_failed = 1
                        # Failure occurs with the confirmation open. A bounded later read
                        # before explicit quit can legitimately be admitted; do not call
                        # a per-file failure a guard abort or claim zero in-flight work.
                    click(observer, 'Quit application')
                    require(child.wait(timeout=5) == 0, 'Confirmed quit did not terminate application')
                    worker.wait_dead(parent_alive=False)
                    if case == 'assessment-quit':
                        no_later_opens(later)
                    else:
                        later.opened()
                        no_later_opens(later)
                elif case == 'assessment-terminate':
                    child.kill()
                    require(child.wait(timeout=5) == -signal.SIGKILL, 'Direct termination not observed')
                    worker.wait_dead(parent_alive=False)
                    no_later_opens(later)
                elif case == 'startup-abort':
                    helper = subprocess.Popen([str(game / 'started-game.exe'), '60'],
                                              executable='/usr/bin/sleep', env={'PATH': ''},
                                              cwd=game, close_fds=True)
                    rows = guard_outcome_rows(observer, 'Assessment aborted', 'startup-abort')
                    worker.wait_dead(parent_alive=True)
                    require(any('Advice from this attempt is withheld.' in name
                                for _, name, _, _ in rows), 'Interrupted withholding absent')
                    require(not any('Recommendation:' in name and 'withheld' not in name
                                    for _, name, _, _ in rows), 'Interrupted actions exposed')
                    no_later_opens(later)
                    terminate_owned(helper)
                    helper = None
                    watch.opened()  # discard reads admitted before the abort
                    no_later_opens(watch)
                    retry_completed(observer, watch, key)
                    retried = 1
                    click(observer, 'Close')
                    require(child.wait(timeout=5) == 0, 'Aborted idle close failed')
                else:
                    expected = ('Installation unavailable' if case == 'invalid-target'
                                else 'Assessment blocked')
                    reason = case if case in ('visibility-incomplete', 'invalid-target') else 'target-running'
                    rows = guard_outcome_rows(observer, expected, reason)
                    names = [name for _, name, _, _ in rows]
                    require(not any(name in ('Partial result', 'Guard: Monitoring completed')
                                    or name.startswith('Static binary ·') for name in names),
                            'Blocked/unavailable attempt presented successful evidence')
                    no_later_opens(watch)
                    if helper is not None:
                        terminate_owned(helper)
                        helper = None
                        # Game exit never retries. The report stays blocked until explicit Retry.
                        no_later_opens(watch)
                        observer.wait(lambda rs: any(name == expected for _, name, _, _ in rs),
                                      'no automatic retry')
                        retry_completed(observer, watch, key)
                        retried = 1
                    click(observer, 'Close')
                    require(child.wait(timeout=5) == 0, 'Blocked idle close failed')
            if capture is not None:
                capture.publish()
            application_diagnostics(log, sandbox, args.backend)
        finally:
            def cleanup(action):
                if capture is None:
                    action()
                else:
                    # A diagnostic cleanup failure is retained and fatal, but
                    # cannot skip remaining owned cleanup or replace the primary.
                    capture.cleanup(action)
            if child is not None:
                cleanup(lambda: terminate_owned(child))
            if worker is not None:
                cleanup(worker.close)
            if helper is not None:
                cleanup(lambda: terminate_owned(helper))
            cleanup(watch.close)
            if later is not None:
                cleanup(later.close)
            cleanup(lambda: require([fingerprint(path) for path in protected] == before,
                                    'Protected fixture bytes/mode/time/tree changed'))
            if announcements is not None:
                cleanup(announcements.close)
    print('GSA_TEST_RESULT=' + json.dumps(dict(case=case, requested=args.backend, actual=args.backend,
          scope=display_scope(args),
          binary_sha256=hashlib.sha256(Path(args.binary).read_bytes()).hexdigest(),
          exercised=1, failed=0, unavailable=0, active_workers=observed_worker,
          worker_failures=worker_failed, kept_operations=kept, explicit_retries=retried, unchanged_fixture=True,
          no_live_owned_worker=True, **observer.counts)), flush=True)
    return 0


def observe(args, *, diagnostics=None):
    sandbox = Path.cwd()
    if args.suite == 'keyboard':
        require(args.backend == 'x11', 'Keyboard checks require isolated Xvfb')
        if args.case == 'keyboard-history':
            return observe_history(args)
        return observe_boundary(args) if args.case == 'keyboard-keep' else observe_keyboard(args)
    if args.suite == 'widgets':
        env = dict(os.environ, GTK_A11Y='test', GSA_TEST_EXPECT_BACKEND=args.backend)
        code, output = bounded_run([args.binary], env=env, cwd=sandbox, timeout=100)
        require(code == 0, 'Native widget harness failed')
        require(f'GSA_DISPLAY_BACKEND={args.backend}' in output, 'Widget backend evidence missing')
        # Consumer target supplies a non-vacuous case summary when introduced in 01-07.
        records = [json.loads(line.removeprefix('GSA_TEST_RESULT=')) for line in output.splitlines()
                   if line.startswith('GSA_TEST_RESULT=')]
        require(len(records) == 1 and records[0]['exercised'] > 0, 'Widget case summary missing')
        require(records[0]['failed'] == records[0]['unavailable'] == 0, 'Widget cases incomplete')
        print(output, end='')
        return 0
    if args.suite in ('lifecycle', 'guard') and args.case != 'positive':
        if diagnostics is not None:
            return observe_boundary(args, diagnostics=diagnostics)
        return observe_boundary(args)
    game, key, digest = fixture(sandbox)
    protected = [sandbox / 'data', sandbox / 'config', sandbox / 'state']
    before = [fingerprint(path) for path in protected]
    watch = ReadWatch(game)
    with tempfile.TemporaryFile() as log:
        child = subprocess.Popen([args.binary], env=dict(os.environ), cwd=sandbox,
                                 stdout=log, stderr=log, close_fds=True)
        try:
            if args.case == 'strict-wayland-unavailable':
                require(child.wait(timeout=STATE_SECONDS) != 0, 'Strict Wayland unexpectedly opened X11')
                actual = 'unavailable'
                counts = {}
            else:
                observer = Observer(child.pid)
                identity = f'{TITLE} · Steam (native launcher) · {key}'
                rows = observer.wait(lambda rs: any(name == identity for _, name, _, _ in rs), 'library row')
                require(not any(name == 'Partial result' for _, name, _, _ in rows), 'Assessment before selection')
                require(not watch.opened(), 'Discovery opened game content')
                require(any(name == 'Discovery coverage' for _, name, _, _ in rows), 'Discovery coverage absent')
                observer.activate(rows, 'Discovery coverage', (observer.api.Role.TOGGLE_BUTTON, observer.api.Role.PUSH_BUTTON), ('activate', 'click'))
                rows = observer.wait(lambda rs: any(name.startswith('Discovery result ') for _, name, _, _ in rs), 'expanded discovery coverage')
                initial_generation = {name for _, name, _, _ in rows if name.startswith('Discovery result ')}
                require(len(initial_generation) == 1, 'Discovery generation absent')
                observer.activate(rows, identity, (observer.api.Role.PUSH_BUTTON,))
                rows = observer.wait(lambda rs: any(name == 'Ready to assess' for _, name, _, _ in rs), 'prepared workspace')
                require(any(name == 'Assess' and description == f'Assess {TITLE}, Steam, installation {key}'
                            for _, name, description, _ in rows), 'Exact accessible Assess description absent')
                # Check stable state AND content opens, not a timing-only success.
                until = time.monotonic() + 0.3
                while time.monotonic() < until:
                    rows = observer.snapshot(time.monotonic() + STATE_SECONDS)
                    require(not watch.opened(), 'Selection started game-content collection')
                    require(not any(name == 'Partial result' for _, name, _, _ in rows), 'Selection started assessment')
                    time.sleep(0.05)
                observer.activate(rows, 'Library', (observer.api.Role.PUSH_BUTTON,))
                rows = observer.wait(lambda rs: any(name == identity and role == observer.api.Role.PUSH_BUTTON
                                                   for _, name, _, role in rs), 'restored library identity')
                # AT-SPI FOCUSED requires global input focus, not only GTK's logical
                # focus widget. Never activate a host window to manufacture that
                # precondition; native keyboard/focus acceptance remains separate.
                require(not watch.opened(), 'Library navigation started game-content collection')
                observer.activate(rows, identity, (observer.api.Role.PUSH_BUTTON,))
                rows = observer.wait(lambda rs: any(name == 'Ready to assess' for _, name, _, _ in rs), 'prepared again without assessment')
                observer.activate(rows, 'Assess', (observer.api.Role.PUSH_BUTTON,))
                rows = observer.wait(lambda rs: any(name in ('Partial result', 'Assessment blocked', 'Assessment failed',
                                                            'Assessment aborted') for _, name, _, _ in rs), 'terminal report')
                names = [name for _, name, _, _ in rows]
                require_available('Partial result' in names, 'Positive guarded assessment unavailable (blocked/aborted/failed)')
                partial_explanation = 'Steam launch settings were read. The launcher’s Windows or Linux selection is unverified.'
                rows = open_collection_details(
                    observer, rows,
                    lambda rs: any(name == 'Guard: Monitoring completed' for _, name, _, _ in rs)
                    and partial_explanation in evidence_contents(rs, 'Assessment details')
                    and 'Collected setup' in evidence_contents(rs, 'Assessment details'),
                    'collection details and assessment limits')
                names = [name for _, name, _, _ in rows]
                summary = evidence_contents(rows, 'Assessment details')
                require(partial_explanation in names, 'Coverage summary absent from the assessment header')
                require('Guard: Monitoring completed' in names, 'Independent completed guard status absent')
                require(partial_explanation in summary,
                        'Exact Partial recovery/limits copy absent')
                require('Partial result' in summary and 'Guard: Monitoring completed' in summary,
                        'Monitoring was confused with assessment coverage')
                require(any(re.fullmatch(r'Attempt 1 · Started \d{2}:\d{2}:\d{2} · Duration \d{2,}:\d{2}(?::\d{2})?', name)
                            for name in names), 'Session attempt/start/duration metadata absent')
                require('Results are not saved automatically' in summary, 'Session-only notice absent')
                require(not any(name.startswith('Previous result —') for name in names), 'First result mislabeled as previous')
                rows = close_collection_details(observer, rows)
                names = [name for _, name, _, _ in rows]
                require('Appearance' in names, 'Appearance navigation absent')
                elapsed = [name for name in names if re.fullmatch(r'Elapsed \d{2,}:\d{2}(?::\d{2})?', name)]
                require(len(elapsed) == 1, 'One terminal elapsed readout required')
                frozen_elapsed = elapsed[0]
                terminal_observed_at = time.monotonic()
                observer.activate(rows, 'Inspect', (observer.api.Role.TOGGLE_BUTTON,), ('click', 'activate', 'toggle'))
                rows = observer.wait(lambda rs: any(name == 'Evidence' and role == observer.api.Role.PAGE_TAB for _, name, _, role in rs), 'Inspect Evidence tab')
                observer.activate(rows, 'Evidence', (observer.api.Role.PAGE_TAB, observer.api.Role.TOGGLE_BUTTON, observer.api.Role.PUSH_BUTTON), ('click', 'activate', 'switch'))
                rows = observer.wait(lambda rs: any(name == 'Evidence & coverage' for _, name, _, _ in rs), 'Evidence view')
                names = [name for _, name, _, _ in rows]
                for area in ('Game settings', 'Launcher', 'Runner / compatibility',
                             'Graphics components', 'System / display', 'Report-wide limits'):
                    require(area in names, 'Required setup area absent: ' + area)
                observer.activate(rows, 'Graphics components', (observer.api.Role.TOGGLE_BUTTON, observer.api.Role.PUSH_BUTTON), ('activate', 'click'))
                rows = observer.wait(lambda rs: any(name == 'Static binary · file 1' for _, name, _, _ in rs), 'expanded graphics evidence')
                require(watch.opened(), 'Explicit Assess did not read synthetic content')
                binary_title = 'Static binary · file 1'
                before_detail = rows
                observer.activate(rows, binary_title, (observer.api.Role.PUSH_BUTTON,))
                rows = observer.wait(lambda rs: f'SHA-256: {digest}' in evidence_contents(rs), 'accepted PE detail')
                names = [name for _, name, _, _ in rows]
                for expected in ('Format: PE32+', 'Evidence: Included · Origin: Binary inspection',
                                 'Actual runtime use: Unknown'):
                    require(expected in evidence_contents(rows), 'Required visible evidence absent: ' + expected)
                rows = dismiss_details(observer, before_detail, rows)
                names = [name for _, name, _, _ in rows]
                observer.activate(rows, 'Appearance', (observer.api.Role.TOGGLE_BUTTON,), ('click', 'activate'))
                rows = observer.wait(lambda rs: any(name.startswith('Display backend: ') for _, name, _, _ in rs), 'display information')
                names = [name for _, name, _, _ in rows]
                require(f'Display backend: {"Wayland" if args.backend == "wayland" else "X11"}' in names, 'Display backend absent')
                if args.case == 'default-x11-fallback':
                    require('Wayland could not be opened. Using X11.' in names, 'Default X11 fallback not disclosed')
                observer.activate(rows, 'Appearance', (observer.api.Role.TOGGLE_BUTTON,), ('click', 'activate'))
                # Keep driving real evidence while checking that terminal time/stage stay frozen.
                until = terminal_observed_at + 1.2
                while time.monotonic() < until:
                    rows = observer.snapshot(time.monotonic() + STATE_SECONDS)
                    names = [name for _, name, _, _ in rows]
                    require([name for name in names if name.startswith('Elapsed ')] == [frozen_elapsed],
                            'Terminal elapsed time did not freeze')
                    require(not any(name in ('Starting assessment…', 'Checking installation…', 'Checking game…',
                                             'Collecting evidence…', 'Assessing results…') for name in names),
                            'Terminal outcome was overwritten by progress')
                    time.sleep(0.05)
                # Explicit refresh must keep the same full key and its in-session report.
                # No fixture edits, clipboard or new assessment; production discovery only.
                watch.opened()
                observer.activate(rows, 'Library', (observer.api.Role.PUSH_BUTTON,))
                rows = observer.wait(lambda rs: any(name == 'Discovery coverage' for _, name, _, _ in rs), 'library coverage after report')
                rows = refresh_library(observer, rows, initial_generation)
                require(any(name == identity for _, name, _, _ in rows), 'Refresh lost installation identity')
                require(any('support tools excluded from the game library' in name for _, name, _, _ in rows), 'Support-tool accounting absent')
                require(any('Policy:' in name for _, name, _, _ in rows), 'Integration policy accounting absent')
                require(not watch.opened(), 'Refresh started game-content collection')
                observer.activate(rows, identity, (observer.api.Role.PUSH_BUTTON,))
                rows = observer.wait(lambda rs: any(name == 'Partial result' for _, name, _, _ in rs), 'retained report after refresh')
                observer.activate(rows, binary_title, (observer.api.Role.PUSH_BUTTON,))
                observer.wait(lambda rs: f'SHA-256: {digest}' in evidence_contents(rs), 'unchanged retained PE evidence')
                require(not watch.opened(), 'Reading retained report started collection')
                counts = observer.counts
                require(all(counts[name] > 0 for name in counts), 'Zero actual accessibility reads')
                actual = args.backend
            log.seek(0, os.SEEK_END)
            require(log.tell() <= MAX_OUTPUT, 'Application diagnostic output limit exceeded')
            log.seek(0)
            output = log.read(MAX_OUTPUT + 1).decode('utf-8', errors='replace')
            require(not any(marker in output for marker in (*PRIVATE, str(sandbox))), 'Private value in application diagnostics')
            diagnostics = [line for line in output.splitlines() if line.startswith('GSA_DISPLAY_BACKEND=')]
            if actual == 'unavailable':
                require(not diagnostics and 'GSA_DISPLAY_UNAVAILABLE' in output, 'Missing strict-backend rejection evidence')
            else:
                require(diagnostics == [f'GSA_DISPLAY_BACKEND={actual}'], 'Missing/mismatched/duplicate actual backend evidence')
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait(timeout=5)
            watch.close()
    require([fingerprint(path) for path in protected] == before, 'Synthetic bytes/modes/mtime/ctime/tree changed')
    print('GSA_TEST_RESULT=' + json.dumps(dict(case=args.case, requested=args.backend, actual=actual,
          scope=display_scope(args),
          binary_sha256=hashlib.sha256(Path(args.binary).read_bytes()).hexdigest(),
          exercised=1, failed=0, unavailable=0, accepted_pe=actual != 'unavailable',
          unchanged_fixture=True, **counts)), flush=True)
    return 0


def evidence_contents(rows, caption='Evidence text'):
    from gi.repository import Atspi
    for node, name, _, _ in rows:
        if name == caption:
            text = node.get_text_iface()
            # The assessment expander and its text view share a caption. Only
            # the text buffer carries the copyable content, not the button.
            if text is None:
                continue
            count = text.get_character_count()
            require(0 <= count <= 65536, 'Synthetic evidence text bound exceeded')
            # Accessible.get_text() is a deprecated interface getter with the
            # same name; explicitly dispatch the Text interface method.
            value = Atspi.Text.get_text(text, 0, count)
            require(isinstance(value, str) and not any(marker in value for marker in PRIVATE),
                    'Private sentinel found in evidence text')
            return value
    return ''


def private_clipboard_text():
    require(os.environ.get('GSA_KEYBOARD_DISPLAY') == os.environ.get('DISPLAY')
            and bool(os.environ.get('DISPLAY')) and 'WAYLAND_DISPLAY' not in os.environ,
            'Clipboard tests require the owned Xvfb display')
    import gi
    gi.require_version('Gdk', '4.0')
    gi.require_version('Gtk', '4.0')
    from gi.repository import Gdk, GLib, Gtk
    # GTK initializes GDK; no window is created. Keep the observer out of the
    # accessibility tree. The already-running application has its own environment.
    os.environ['GTK_A11Y'] = 'none'
    require(Gtk.init_check(), 'Private clipboard initialization failed')
    display = Gdk.Display.get_default()
    require(display is not None, 'Private clipboard display unavailable')
    result = {}
    def received(clipboard, response):
        result['text'] = clipboard.read_text_finish(response)
    display.get_clipboard().read_text_async(None, received)
    deadline = time.monotonic() + 3
    while 'text' not in result and time.monotonic() < deadline:
        GLib.MainContext.default().iteration(False)
        time.sleep(0.005)
    require('text' in result, 'Private clipboard read timed out')
    return result['text']


class Keyboard:
    """Real key events on the owned Xvfb display, with AT-SPI only for observation."""
    KEYS = {'Tab': 0xff09, 'Return': 0xff0d, 'Escape': 0xff1b, 'space': 0x20,
            'Home': 0xff50, 'End': 0xff57, 'Down': 0xff54, 'Up': 0xff52, 'Left': 0xff51, 'Right': 0xff53,
            'BackSpace': 0xff08, **{letter: ord(letter) for letter in 'abcdefghijklmnopqrstuvwxyz'}}

    def __init__(self, observer):
        require(os.environ.get('GSA_KEYBOARD_DISPLAY') == os.environ.get('DISPLAY')
                and bool(os.environ.get('DISPLAY')) and 'WAYLAND_DISPLAY' not in os.environ,
                'Keyboard input is only allowed on the owned Xvfb display')
        self.observer = observer
        self.keys = 0

    def press(self, name, *, shift=False, control=False):
        api = self.observer.api
        modifiers = (1 if shift else 0) | (4 if control else 0)
        try:
            if modifiers:
                require(api.generate_keyboard_event(modifiers, None, api.KeySynthType.LOCKMODIFIERS),
                        'Modifier press failed')
            require(api.generate_keyboard_event(self.KEYS[name], None, api.KeySynthType.SYM),
                    'Key delivery failed')
            self.keys += 1
        finally:
            if modifiers:
                require(api.generate_keyboard_event(modifiers, None, api.KeySynthType.UNLOCKMODIFIERS),
                        'Modifier release failed')
        time.sleep(0.06)  # Allow native event delivery; every action has a state assertion below.

    def focused(self, rows):
        return [node for node, _, _, _ in rows
                if node.get_state_set().contains(self.observer.api.StateType.FOCUSED)]

    def has_focus(self, rows, name, *, exact=False):
        targets = {node for node, text, _, _ in rows if text == name}
        for node in self.focused(rows):
            for _ in range(20):
                if node in targets:
                    return True
                if exact:
                    break
                node = node.get_parent()
                if node is None or node.get_process_id() != self.observer.pid:
                    break
        return False

    def tab_to(self, name, *, reverse=False, exact=False):
        for _ in range(60):
            rows = self.observer.snapshot(time.monotonic() + STATE_SECONDS)
            require(not any(node.get_role() == self.observer.api.Role.TABLE_CELL
                            for node in self.focused(rows)), 'Decorative layout cell became a Tab stop')
            if self.has_focus(rows, name, exact=exact):
                return rows
            self.press('Tab', shift=reverse)
        raise AssertionError('Keyboard target unreachable: ' + name)

    def wait_focus(self, name):
        return self.observer.wait(lambda rows: self.has_focus(rows, name), 'keyboard focus: ' + name)


class Announcements:
    """Observe polite announcements on this private bus; never start speech/audio."""
    def __init__(self, observer, rows):
        from gi.repository import GLib
        self.context = GLib.MainContext.default()
        observer.api.set_main_context(self.context)
        self.observer = observer
        self.messages = []
        self.error = None
        app = rows[0][0].get_application()
        require(app is not None and app.get_process_id() == observer.pid,
                'Announcement listener requires the owned application')
        self.listener = observer.api.EventListener.new(self.received)
        require(self.listener.register_with_app('object:announcement', None, app),
                'Announcement subscription failed')

    def received(self, event, _data=None):
        # GI callbacks cannot propagate exceptions to the scenario. Retain the
        # first error and raise it from drain instead of silently losing evidence.
        try:
            require(event.source.get_process_id() == self.observer.pid,
                    'Unowned announcement source')
            require(event.type == 'object:announcement', 'Unexpected accessibility event')
            require(event.detail1 == self.observer.api.Live.POLITE, 'Announcement must be polite')
            message = event.any_data
            require(isinstance(message, str) and len(message) <= 8192,
                    'Invalid announcement payload')
            require(not any(marker in message for marker in PRIVATE), 'Private announcement payload')
            require(len(self.messages) < 32, 'Excessive announcements')
            self.messages.append(message)
        except Exception as error:
            if self.error is None:
                self.error = error

    def drain(self):
        deadline = time.monotonic() + 1
        while self.context.pending():
            require(time.monotonic() < deadline, 'Announcement delivery exceeded bound')
            self.context.iteration(False)
        if self.error is not None:
            raise self.error
        return self.messages

    def completed(self, *, copied=False):
        messages = self.drain()
        if not copied:
            require(len(messages) <= 2, 'Repeated assessment announcements')
            if len(messages) != 2:
                return False
        else:
            require(len(messages) <= 4, 'Repeated assessment announcements')
            if len(messages) < 3:
                return False
        require(messages[0] == f'Starting assessment for {TITLE}.', 'Assessment start not announced')
        require(messages[1].startswith(f'{TITLE}. Partial result. '), 'Result or recovery not announced')
        if copied:
            tail = messages[2:]
            if tail not in (['Evidence copied'], ['A toast appeared: Evidence copied', 'Evidence copied']):
                if tail == ['A toast appeared: Evidence copied']:
                    return False
                require(False, 'Copy confirmation not announced')
        require('Elapsed ' not in ''.join(messages), 'Timer became a live announcement')
        return True

    def close(self):
        require(self.listener.deregister('object:announcement'), 'Announcement unsubscribe failed')


def observe_keyboard(args):
    require(args.backend == 'x11', 'Keyboard checks require isolated Xvfb')
    sandbox = Path.cwd()
    game, key, digest = fixture(sandbox)
    cover = sandbox / 'data/Steam/appcache/librarycache/900000001' / ('a' * 40) / 'library_capsule.jpg'
    cover.parent.mkdir(parents=True)
    shutil.copyfile(ROOT / 'tests/fixtures/steam/library_capsule.jpg', cover)
    app_env = os.environ.copy()
    # GdkPixbuf with glycin resolves its sandbox helper through PATH when decoding a cover.
    if bwrap := shutil.which('bwrap', path=os.defpath):
        helpers = sandbox / 'runtime/artwork-tools'
        helpers.mkdir()
        (helpers / 'bwrap').symlink_to(bwrap)
        app_env['PATH'] = str(helpers)
    launch_config = sandbox / 'data/Steam/userdata/76561199999999999/config/localconfig.vdf'
    launch_config.write_text(launch_config.read_text().replace('%command%', 'VKD3D_FRAME_RATE=60 %command%'))
    protected = [sandbox / name for name in ('data', 'config', 'state')]
    before = [fingerprint(path) for path in protected]
    watch = ReadWatch(game)
    announcements = None
    with tempfile.TemporaryFile() as log:
        child = subprocess.Popen([args.binary], env=app_env, cwd=sandbox,
                                 stdout=log, stderr=log, close_fds=True)
        try:
            observer = Observer(child.pid)
            keys = Keyboard(observer)
            identity = f'{TITLE} · Steam (native launcher) · {key}'
            rows = button_rows(observer, identity)
            accessible_heading(observer, rows, 'Game library', 1)
            observer.wait(lambda rs: any(name == f'Cover for {TITLE}' for _, name, _, _ in rs),
                          'local library artwork')
            announcements = Announcements(observer, rows)
            keys.tab_to('Search game library')
            for letter in 'missing':
                keys.press(letter)
            observer.wait(lambda rs: any(name == 'No matching games' for _, name, _, _ in rs)
                          and not any(name == identity for _, name, _, _ in rs), 'empty library search')
            keys.press('Escape')
            button_rows(observer, identity)
            keys.wait_focus('Search game library')
            for letter in 'steam':
                keys.press(letter)
            observer.wait(lambda rs: any(name == '1 installation · 0 saved profiles' for _, name, _, _ in rs),
                          'launcher search')
            keys.tab_to('All launchers', exact=True)
            keys.press('Right')
            keys.wait_focus('Steam')
            keys.press('space')
            observer.wait(lambda rs: any(name == '1 installation' for _, name, _, _ in rs), 'Steam launcher filter')
            require(not watch.opened(), 'Filtering the library started collection')
            keys.tab_to('Has suggested changes')
            keys.tab_to(identity)
            keys.press('Return')
            observer.wait(lambda rs: any(name == 'Ready to assess' for _, name, _, _ in rs),
                          'keyboard selection')
            require(not watch.opened(), 'Keyboard selection started collection')
            keys.tab_to('Assess', reverse=True)
            keys.press('space')
            rows = observer.wait(lambda rs: keyboard_assessment_ready(observer, rs),
                                 'keyboard assessment')
            accessible_window_title(observer, rows, TITLE)
            if any(name == 'No matching recommendation' for _, name, _, _ in rows):
                accessible_heading(observer, rows, 'No matching recommendation', 2)
            elif any(re.fullmatch(r'Already good · [1-9][0-9]* settings?', name) for _, name, _, _ in rows):
                summary_name = next(name for _, name, _, role in rows
                                    if role == observer.api.Role.HEADING and name.startswith('Already good · '))
                accessible_heading(observer, rows, summary_name, 2)
            else:
                rec_name = next(name for _, name, _, role in rows
                                if role == observer.api.Role.HEADING and name.startswith('RECOMMENDED CHANGES ('))
                accessible_heading(observer, rows, rec_name, 3)
            keys.tab_to('Inspect')
            keys.press('space')
            rows = observer.wait(lambda rs: any(name == 'Back to Advice' for _, name, _, _ in rs)
                                 and any(name == 'Diagnostics' and role == observer.api.Role.PAGE_TAB for _, name, _, role in rs),
                                 'Inspect view')
            for section in ('Game & Binaries', 'Proton & Runner', 'GPU & Vulkan', 'Host Capabilities'):
                require(any(name == section for _, name, _, _ in rows), 'Missing Inspect Diagnostics section: ' + section)
            keys.tab_to('Back to Advice')
            keys.press('space')
            observer.wait(lambda rs: not any(name == 'Back to Advice' for _, name, _, _ in rs), 'return to Advice')
            keys.tab_to('Inspect')
            keys.press('space')
            observer.wait(lambda rs: any(name == 'Back to Advice' for _, name, _, _ in rs), 're-enter Inspect view')
            keys.tab_to('Diagnostics')
            keys.press('Right')
            keys.press('space')
            rows = observer.wait(lambda rs: any(name == 'Collected settings' for _, name, _, _ in rs), 'Settings view')
            accessible_heading(observer, rows, 'Collected settings', 2)
            observer.wait(lambda _: announcements.completed(), 'polite assessment announcements')
            for caption in ('Category', 'Finding status'):
                controls = [node for node, name, _, role in rows
                            if name == caption and role == observer.api.Role.COMBO_BOX]
                require(len(controls) == 1, 'Missing named filter')
                labels = [relation.get_target(i) for relation in controls[0].get_relation_set()
                          if relation.get_relation_type() == observer.api.RelationType.LABELLED_BY
                          for i in range(relation.get_n_targets())]
                require(len(labels) == 1 and labels[0].get_process_id() == observer.pid
                        and labels[0].get_name() == caption, 'Filter label association missing')
            require(watch.opened(), 'Keyboard assessment did not collect')
            require(not any(name in ('Frame-limit overview', 'Your FPS goal',
                                     'Frame-limit comparison goal', 'Target FPS')
                            for _, name, _, _ in rows),
                    'Paused FPS controls appeared in the accessible tree')
            keys.tab_to('Search settings')
            for letter in 'zzzz':
                keys.press(letter)
            observer.wait(lambda rs: any(name.startswith('No settings match these filters.') for _, name, _, _ in rs)
                          and not any(description.startswith('Current: ') for _, _, description, _ in rs),
                          'keyboard settings search')
            keys.press('Escape')
            keys.wait_focus('Search settings')
            observer.wait(lambda rs: any(description.startswith('Current: ') for _, _, description, _ in rs),
                          'keyboard clear settings search')
            keys.tab_to('Category')
            keys.press('space')
            keys.press('End')
            keys.press('Return')
            observer.wait(lambda rs: not any(name == 'Graphics components' for _, name, _, _ in rs),
                          'keyboard category filter')
            keys.press('space')
            keys.press('Home')
            keys.press('Return')
            observer.wait(lambda rs: any(name == 'Graphics components' for _, name, _, _ in rs),
                          'keyboard clear category filter')
            rows = keys.tab_to('High priority', reverse=True)
            require(any(name == 'High priority' and description.startswith('0 matching findings.')
                        for _, name, description, _ in rows), 'Priority count is missing or includes unranked findings')
            keys.press('space')
            observer.wait(lambda rs: any(name.startswith('No settings match these filters.') for _, name, _, _ in rs)
                          and not any(description.startswith('Current: ') for _, _, description, _ in rs),
                          'keyboard priority filter')
            keys.tab_to('Reset filters', reverse=True)
            keys.press('space')
            observer.wait(lambda rs: any(description.startswith('Current: ') for _, _, description, _ in rs),
                          'keyboard reset filters')
            keys.tab_to('Finding status')
            keys.press('space')
            keys.press('Escape')
            keys.wait_focus('Finding status')
            rows = observer.snapshot(time.monotonic() + STATE_SECONDS)
            cards = [name for _, name, description, role in rows
                     if role == observer.api.Role.PUSH_BUTTON and description.startswith('Current: ')]
            require(bool(cards), 'Keyboard scenario requires real settings cards')
            before_detail = keys.tab_to(cards[0])
            keys.press('Return')
            rows = button_rows(observer, 'Close details')
            keys.press('Tab')
            keys.tab_to('Close details')
            dismiss_details(observer, before_detail, rows, request=lambda: keys.press('Escape'))
            keys.wait_focus(cards[0])
            keys.tab_to('Settings', exact=True)
            keys.press('Right')
            keys.press('space')
            rows = observer.wait(lambda rs: any(name == 'Evidence & coverage' for _, name, _, _ in rs), 'Evidence view')
            accessible_heading(observer, rows, 'Evidence & coverage', 2)
            keys.tab_to('Graphics components')
            keys.press('space')
            title = 'Static binary · file 1'
            button_rows(observer, title)
            before_detail = keys.tab_to(title)
            keys.press('Return')
            rows = observer.wait(lambda rs: f'SHA-256: {digest}' in evidence_contents(rs),
                                 'keyboard evidence detail')
            accessible_heading(observer, rows, title, 1)
            expected_evidence = evidence_contents(rows)
            rows = keys.tab_to('Evidence text')
            keys.press('a', control=True)
            rows = observer.snapshot(time.monotonic() + STATE_SECONDS)
            text = next(node for node, name, _, _ in rows if name == 'Evidence text').get_text_iface()
            require(text.get_n_selections() == 1, 'Ctrl+A did not select evidence')
            selection = observer.api.Text.get_selection(text, 0)
            require(selection.start_offset == 0 and selection.end_offset == text.get_character_count(),
                    'Selection does not span all evidence paragraphs')
            keys.press('c', control=True)
            require(private_clipboard_text() == expected_evidence, 'Ctrl+C did not copy all evidence')
            keys.press('Home')
            keys.press('x')
            rows = observer.snapshot(time.monotonic() + STATE_SECONDS)
            require(evidence_contents(rows) == expected_evidence, 'Read-only evidence was edited')
            keys.tab_to('Copy all', reverse=True)
            keys.press('space')
            require(private_clipboard_text() == expected_evidence, 'Copy all did not copy the complete evidence')
            observer.wait(lambda _: announcements.completed(copied=True), 'copy confirmation announcement')
            rows = observer.snapshot(time.monotonic() + STATE_SECONDS)
            if any(name == 'Dismiss' and role == observer.api.Role.PUSH_BUTTON for _, name, _, role in rows):
                keys.press('Escape')
                rows = observer.wait(
                    lambda rs: not any(name == 'Dismiss' and role == observer.api.Role.PUSH_BUTTON for _, name, _, role in rs),
                    'dismiss copy toast',
                )
            dismiss_details(observer, before_detail, rows, request=lambda: keys.press('Escape'))
            before_detail = keys.wait_focus(title)
            keys.press('Return')
            rows = button_rows(observer, 'Close details')
            keys.tab_to('Close details')
            dismiss_details(observer, before_detail, rows, request=lambda: keys.press('space'))
            keys.wait_focus(title)
            keys.tab_to('Evidence', reverse=True, exact=True)
            keys.press('Left')
            keys.press('space')
            observer.wait(lambda rs: any(name == 'Collected settings' for _, name, _, _ in rs), 'return to Settings')
            keys.tab_to('High priority', reverse=True)
            keys.press('space')
            observer.wait(lambda rs: any(name.startswith('No settings match these filters.') for _, name, _, _ in rs),
                          'priority before navigation')
            keys.tab_to('Library', reverse=True)
            keys.press('space')
            keys.wait_focus(identity)
            rows = observer.snapshot(time.monotonic() + STATE_SECONDS)
            require(any(name == '1 installation' for _, name, _, _ in rows)
                    and evidence_contents(rows, 'Search game library') == 'steam',
                    'Returning to the library cleared the launcher or search')
            keys.press('Return')
            observer.wait(lambda rs: any(name == 'Partial result' for _, name, _, _ in rs)
                          and any(name.startswith('No settings match these filters.') for _, name, _, _ in rs),
                          'retained result and priority filter after keyboard navigation')
            require(announcements.completed(copied=True), 'Navigation repeated assessment announcements')
            announcements.close()
            announcements = None
            keys.press('q', control=True)
            require(child.wait(timeout=5) == 0, 'Keyboard quit failed')
            application_diagnostics(log, sandbox, args.backend)
        finally:
            try:
                if announcements is not None:
                    announcements.close()
            finally:
                terminate_owned(child)
                watch.close()
    require([fingerprint(path) for path in protected] == before, 'Keyboard flow changed fixture data')
    print('GSA_TEST_RESULT=' + json.dumps(dict(case=args.case, requested=args.backend, actual=args.backend,
          scope=display_scope(args), binary_sha256=hashlib.sha256(Path(args.binary).read_bytes()).hexdigest(),
          exercised=1, failed=0, unavailable=0, key_events=keys.keys, unchanged_fixture=True,
          semantic_headings=5, named_filters=2, priority_filters=True, polite_announcements=3,
          evidence_select_all=True, evidence_copy_all=True, evidence_read_only=True,
          fps_controls_hidden=True, settings_search=True,
          **observer.counts)), flush=True)
    return 0


def open_more_menu(keys, observer):
    keys.tab_to('More')
    keys.press('space')
    return observer.wait(
        lambda rs: any(name == 'Collection details' and role == observer.api.Role.PUSH_BUTTON
                       for _, name, _, role in rs),
        'More menu popover',
    )


def ensure_setting_visible(keys, observer, value):
    rows = observer.snapshot(time.monotonic() + STATE_SECONDS)
    if any(f'MESA_SHADER_CACHE_DISABLE={value}' in name for _, name, _, _ in rows):
        return rows
    if any(name == 'Inspect' for _, name, _, _ in rows):
        keys.tab_to('Inspect')
        keys.press('space')
        observer.wait(lambda rs: any(name == 'Back to Advice' for _, name, _, _ in rs), 'Inspect mode')
    elif any(name == 'Open Inspect' for _, name, _, _ in rows):
        keys.tab_to('Open Inspect')
        keys.press('space')
        observer.wait(lambda rs: any(name == 'Back to Advice' for _, name, _, _ in rs), 'Open Inspect mode')
    keys.tab_to('Diagnostics')
    keys.press('Right')
    keys.press('space')
    return observer.wait(
        lambda rs: any(f'MESA_SHADER_CACHE_DISABLE={value}' in name for _, name, _, _ in rs),
        f'MESA_SHADER_CACHE_DISABLE={value}',
    )


def observe_history(args):
    """Save/restart/compare with real keys and only synthetic private app data."""
    require(args.backend == 'x11', 'History keyboard checks require isolated Xvfb')
    sandbox = Path.cwd()
    _, key, _ = fixture(sandbox)
    config = sandbox / 'data/Steam/userdata/76561199999999999/config/localconfig.vdf'
    original = config.read_text()
    history = sandbox / 'data/gamesetupadvisor/snapshots'
    identity = f'{TITLE} · Steam (native launcher) · {key}'
    protected = [sandbox / name for name in ('data/Steam', 'config', 'state')]
    immutable = {}
    total_keys = 0
    for index, value in enumerate(('true', 'false')):
        config.write_text(original.replace('%command%', f'MESA_SHADER_CACHE_DISABLE={value} %command%'))
        before = [fingerprint(path) for path in protected]
        with tempfile.TemporaryFile() as log:
            child = subprocess.Popen([args.binary], env=dict(os.environ), cwd=sandbox,
                                     stdout=log, stderr=log, close_fds=True)
            try:
                observer = Observer(child.pid)
                keys = Keyboard(observer)
                button_rows(observer, identity)
                keys.tab_to(identity)
                keys.press('Return')
                observer.wait(lambda rs: any(name == 'Ready to assess' for _, name, _, _ in rs),
                              'history game selection')
                if index == 0:
                    require(not history.exists(), 'History was saved without an explicit request')
                else:
                    open_more_menu(keys, observer)
                    keys.tab_to('Saved assessments')
                    keys.press('space')
                    button_rows(observer, 'Open saved assessment')
                    keys.tab_to('Open saved assessment')
                    keys.press('Return')
                    observer.wait(lambda rs: any(name == 'Historical result · current setup has not been checked'
                                                 for _, name, _, _ in rs), 'reopened original assessment after restart')
                    ensure_setting_visible(keys, observer, 'true')
                    keys.press('Escape')
                    keys.wait_focus('More')
                keys.tab_to('Assess', reverse=True)
                keys.press('space')
                observer.wait(lambda rs: keyboard_assessment_ready(observer, rs), 'current history assessment')
                ensure_setting_visible(keys, observer, value)
                open_more_menu(keys, observer)
                keys.tab_to('Save assessment')
                keys.press('space')
                observer.wait(lambda rs: any(name == 'Assessment saved' for _, name, _, _ in rs)
                              and any(name.startswith('Saved locally · captured ') for _, name, _, _ in rs),
                              'explicit local save')
                keys.press('Escape')
                keys.wait_focus('More')
                captures = {path.name: path.read_bytes() for path in history.glob('*.json')
                            if path.name != 'local-instance.json'}
                require(len(captures) == index + 1, 'Save did not publish exactly one capture')
                require(all(captures.get(name) == data for name, data in immutable.items()),
                        'An earlier capture changed')
                require(not any(secret.encode() in data for secret in PRIVATE for data in captures.values()),
                        'Saved history exposed private fixture data')
                saved_name, = set(captures) - set(immutable)
                immutable = captures
                if index:
                    open_more_menu(keys, observer)
                    keys.tab_to('Saved assessments')
                    keys.press('space')
                    rows = observer.wait(lambda rs: sum(role == observer.api.Role.CHECK_BOX and description == 'Select this saved assessment for comparison'
                                                       for _, _, description, role in rs) == 2,
                                         'two history selections')
                    names = [name for _, name, description, role in rows if role == observer.api.Role.CHECK_BOX
                             and description == 'Select this saved assessment for comparison']
                    require(len(set(names)) == 2, 'Saved captures need distinct selection labels')
                    for name in names:
                        keys.tab_to(name)
                        keys.press('space')
                    keys.tab_to('Compare selected (2/2)')
                    keys.press('Return')
                    rows = observer.wait(lambda rs: any(name == 'What changed?' for _, name, _, _ in rs)
                                         and any(name == 'MESA_SHADER_CACHE_DISABLE' for _, name, _, _ in rs),
                                         'visual history comparison')
                    accessible_heading(observer, rows, 'What changed?', 1)
                    keys.tab_to('Comparison details')
                    keys.press('Return')
                    rows = observer.wait(lambda rs: 'Earlier assessment\ntrue\nSteam launch options' in evidence_contents(rs)
                                         and 'Later assessment\nfalse\nSteam launch options' in evidence_contents(rs),
                                         'exact saved before and after values')
                    expected = evidence_contents(rows)
                    keys.tab_to('Copy all')
                    keys.press('space')
                    require(private_clipboard_text() == expected, 'History details were not fully copied')
                    rows = observer.snapshot(time.monotonic() + STATE_SECONDS)
                    if any(name == 'Dismiss' and role == observer.api.Role.PUSH_BUTTON for _, name, _, role in rows):
                        keys.press('Escape')
                        observer.wait(
                            lambda rs: not any(name == 'Dismiss' and role == observer.api.Role.PUSH_BUTTON for _, name, _, role in rs),
                            'dismiss history copy toast',
                        )
                    keys.press('Escape')
                    keys.wait_focus('Comparison details')
                    keys.tab_to('Close history', reverse=True)
                    keys.press('space')
                    keys.wait_focus('More')
                    observer.wait(lambda rs: any('MESA_SHADER_CACHE_DISABLE=false' in name for _, name, _, _ in rs)
                                  and not any(name == 'What changed?' for _, name, _, _ in rs),
                                  'current result preserved after comparison')
                    open_more_menu(keys, observer)
                    keys.tab_to('Saved assessments')
                    keys.press('space')
                    button_rows(observer, 'Open saved assessment')
                    keys.tab_to('Open saved assessment')
                    keys.press('Return')
                    observer.wait(lambda rs: any(name == 'Historical result · current setup has not been checked'
                                                 for _, name, _, _ in rs), 'latest saved assessment')
                    ensure_setting_visible(keys, observer, 'false')
                    for cancel in ('Return', 'Escape'):
                        keys.tab_to('Remove saved assessment')
                        keys.press('space')
                        button_rows(observer, 'Keep assessment')
                        keys.wait_focus('Keep assessment')
                        keys.press(cancel)
                        keys.wait_focus('Remove saved assessment')
                        require(all((history / name).read_bytes() == data for name, data in immutable.items()),
                                'Dismissal removed or changed a saved assessment')
                    keys.press('space')
                    button_rows(observer, 'Keep assessment')
                    keys.tab_to('Remove saved assessment')
                    keys.press('space')
                    observer.wait(lambda rs: any(name == 'Saved assessment removed.' for _, name, _, _ in rs),
                                  'explicit saved-assessment removal')
                    require(not (history / saved_name).exists(), 'Confirmed removal retained the capture')
                    require(all((history / name).read_bytes() == data for name, data in immutable.items()
                                if name != saved_name), 'Removal changed another assessment')
                    keys.tab_to('Close history', reverse=True)
                    keys.press('space')
                    keys.wait_focus('More')
                    observer.wait(lambda rs: any('MESA_SHADER_CACHE_DISABLE=false' in name for _, name, _, _ in rs),
                                  'current result retained after saved-copy removal')
                    open_more_menu(keys, observer)
                    keys.tab_to('Save assessment')
                    keys.press('space')
                    observer.wait(lambda rs: any(name == 'Assessment saved' for _, name, _, _ in rs),
                                  'save retained current result again')
                    keys.press('Escape')
                    keys.wait_focus('More')
                    require(all((history / name).read_bytes() == data for name, data in immutable.items()),
                            'Saving again changed the original capture')
                keys.press('q', control=True)
                require(child.wait(timeout=5) == 0, 'History keyboard quit failed')
                application_diagnostics(log, sandbox, args.backend)
                total_keys += keys.keys
            finally:
                terminate_owned(child)
        require([fingerprint(path) for path in protected] == before, 'History flow changed game or launcher data')
    print('GSA_TEST_RESULT=' + json.dumps(dict(case=args.case, requested=args.backend, actual=args.backend,
          scope=display_scope(args), binary_sha256=hashlib.sha256(Path(args.binary).read_bytes()).hexdigest(),
          exercised=1, failed=0, unavailable=0, key_events=total_keys, unchanged_fixture=True,
          explicit_saves=3, restart_reopen=True, visual_comparison=True, history_copy_all=True,
          confirmed_removal=True, removal_safe_default=True, removal_escape_preserves=True,
          current_result_retained=True, immutable_history=True, **observer.counts)), flush=True)
    return 0


def keyboard_assessment_ready(observer, rows):
    """One complete semantic view, not an earlier status-only AT-SPI sample.

    Widget/property publication is asynchronous. Keep the assessment wait's
    original deadline and require every heading in the SAME complete snapshot;
    a persistent missing/duplicate heading or wrong level still fails the test.
    """
    if not any(name == 'Partial result' for _, name, _, _ in rows):
        return False
    if any(name == 'Ready to assess' for _, name, _, _ in rows):
        return False
    groupings = [node for node, name, _, role in rows
                 if name == TITLE and role == observer.api.Role.GROUPING]
    labels = [node for node, name, _, role in rows
              if name == TITLE and role == observer.api.Role.LABEL]
    if len(groupings) != 1 or not labels:
        return False
    empty_headings = [
        node for node, name, _, role in rows
        if role == observer.api.Role.HEADING
        and re.fullmatch(
            r'No matching recommendation|No renderer or GPU change suggested|Already good · [1-9][0-9]* settings?',
            name,
        )
    ]
    rec_headings = [
        node for node, name, _, role in rows
        if role == observer.api.Role.HEADING
        and re.fullmatch(r'RECOMMENDED CHANGES \([1-9][0-9]*\)', name)
    ]
    overlap_headings = [
        node for node, name, _, role in rows
        if role == observer.api.Role.HEADING
        and name == 'Overlapping settings'
    ]
    detail_headings = [
        node for node, _, _, role in rows
        if role == observer.api.Role.HEADING
        and not any(node is empty for empty in empty_headings)
        and node.get_attributes().get('level') == '2'
    ]
    if empty_headings:
        if len(empty_headings) != 1 or rec_headings or overlap_headings or detail_headings:
            return False
        return empty_headings[0].get_attributes().get('level') == '2'
    if len(rec_headings) > 1 or len(overlap_headings) > 1 or (not rec_headings and not overlap_headings):
        return False
    if any(node.get_attributes().get('level') != '3' for node in rec_headings + overlap_headings):
        return False
    return len(detail_headings) == 1


def accessible_window_title(observer, rows, title):
    groupings = [node for node, name, _, role in rows
                 if name == title and role == observer.api.Role.GROUPING]
    labels = [node for node, name, _, role in rows
              if name == title and role == observer.api.Role.LABEL]
    require(len(groupings) == 1 and len(labels) >= 1,
            f"Missing or ambiguous workspace title: title='{title}', groupings={len(groupings)}, labels={len(labels)}")


def accessible_heading(observer, rows, title, level):
    headings = [node for node, name, _, role in rows
                if name == title and role == observer.api.Role.HEADING]
    if len(headings) != 1:
        found_headings = [(name, role.value_name if hasattr(role, 'value_name') else str(role)) for _, name, _, role in rows if role == observer.api.Role.HEADING]
        require(len(headings) == 1, f"Missing or ambiguous semantic heading: title='{title}', found={len(headings)}, all={found_headings}")
    require(headings[0].get_attributes().get('level') == str(level), 'Incorrect heading level')


class NativeResult(unittest.TextTestResult):
    """Unavailable is unsuccessful, but distinct from an exercised failure."""
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.unavailable = []

    def addError(self, test, err):
        if isinstance(err[1], RequiredUnavailable):
            self.unavailable.append(test)
        super().addError(test, err)

    def addSkip(self, test, reason):
        # A consumer cannot turn mandatory coverage into a successful unittest skip.
        error = RequiredUnavailable('Mandatory native case was skipped')
        self.addError(test, (type(error), error, None))


def display_scope(args):
    return args.wayland_display + '-wayland' if args.backend == 'wayland' else 'xvfb-x11'


def suite_summary(args, exercised, failed, unavailable):
    print(json.dumps(dict(suite=args.suite, requested=args.backend,
                         scope=display_scope(args),
                         exercised=exercised, failed=failed, unavailable=unavailable)), flush=True)


def main(*, diagnostics=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--suite', choices=('tracer', 'widgets', 'lifecycle', 'guard', 'keyboard'), required=True)
    parser.add_argument('--backend', choices=('wayland', 'x11'), default='x11',
                        help='x11 uses isolated Xvfb (default); wayland opens host desktop windows')
    parser.add_argument('--wayland-display', choices=('host', 'headless'), default='host',
                        help='headless uses a private virtual KWin display with no desktop windows')
    parser.add_argument('--binary')
    parser.add_argument('--internal', choices=('session', 'observer'), help=argparse.SUPPRESS)
    parser.add_argument('--case', help=argparse.SUPPRESS)
    args = parser.parse_args()
    if diagnostics is not None:
        try:
            diagnostics.validate(args)
        except Exception as error:
            print(failure_diagnostic(error), flush=True)
            return 1
    if args.internal:
        try:
            if diagnostics is not None:
                return (session(args, diagnostics=diagnostics) if args.internal == 'session'
                        else observe(args, diagnostics=diagnostics))
            return session(args) if args.internal == 'session' else observe(args)
        except RequiredUnavailable as error:
            print(failure_diagnostic(error), flush=True)
            return 2
        except Exception as error:
            print(failure_diagnostic(error), flush=True)
            return 1
    cases = (['default-wayland', 'strict-wayland'] if args.backend == 'wayland'
             else ['explicit-x11', 'default-x11-fallback', 'strict-wayland-unavailable'])
    if args.suite == 'widgets':
        cases = ['strict-wayland' if args.backend == 'wayland' else 'explicit-x11']
    elif args.suite == 'lifecycle':
        cases = list(LIFECYCLE_CASES)
    elif args.suite == 'guard':
        cases = list(GUARD_CASES)
    elif args.suite == 'keyboard':
        cases = ['keyboard-workspace', 'keyboard-keep', 'keyboard-history']
    try:
        require(args.suite != 'keyboard' or args.backend == 'x11',
                'Keyboard tests may only use isolated Xvfb; host input is forbidden')
        if args.case:
            require(args.case in cases, 'Case does not belong to the requested suite')
            cases = [args.case]
        require(args.backend != 'x11' or args.wayland_display == 'host', 'X11 does not accept a Wayland display mode')
        endpoint = preflight(args.backend, args.wayland_display)
        binary = resolve_binary(args.binary, args.suite)
    except (RequiredUnavailable, FileNotFoundError, PermissionError) as error:
        print(failure_diagnostic(error), flush=True)
        suite_summary(args, 0, 0, len(cases))
        return 1
    except Exception as error:
        # Unexpected setup/build/API errors remain visible failures; no case ran.
        print(failure_diagnostic(error), flush=True)
        suite_summary(args, 0, 1, len(cases))
        return 1

    class NativeTracer(unittest.TestCase):
        def run_case(self, case):
            if diagnostics is not None:
                return launch_case(binary, args.backend, case, endpoint, args.suite,
                                   diagnostics=diagnostics, wayland_display=args.wayland_display)
            launch_case(binary, args.backend, case, endpoint, args.suite, wayland_display=args.wayland_display)

    for case in cases:
        setattr(NativeTracer, 'test_' + case.replace('-', '_'), lambda self, name=case: self.run_case(name))
    result = unittest.TextTestRunner(verbosity=2, resultclass=NativeResult).run(
        unittest.defaultTestLoader.loadTestsFromTestCase(NativeTracer))
    unavailable = len(result.unavailable)
    suite_summary(args, result.testsRun - unavailable,
                  len(result.failures) + len(result.errors) - unavailable,
                  unavailable + max(0, len(cases) - result.testsRun))
    return 0 if result.testsRun == len(cases) and result.wasSuccessful() and not unavailable else 1


if __name__ == '__main__':
    sys.exit(main())
