#!/usr/bin/env python3
"""Exercise real guard/worker lifecycle using isolated synthetic files/processes."""
import ctypes
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
BINARY = ROOT / 'target/debug/gsadvisor'


def process(pid):
    """Test orchestration uses the same allowlisted stat/cmdline fields."""
    try:
        data = Path(f'/proc/{pid}/stat').read_bytes()
        fields = data[data.rindex(b')') + 2:].split()
        return fields[0], int(fields[1]), fields[19]
    except (FileNotFoundError, ProcessLookupError):
        return None


def wait_worker(parent):
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline and parent.poll() is None:
        for entry in Path('/proc').iterdir():
            if not entry.name.isdigit():
                continue
            metadata = process(int(entry.name))
            if metadata and metadata[1] == parent.pid:
                try:
                    if b'--__inspection-worker-v1' in (entry / 'cmdline').read_bytes():
                        return int(entry.name), metadata[2]
                except (FileNotFoundError, ProcessLookupError):
                    pass
        time.sleep(0.005)
    output, errors = parent.communicate(timeout=8)
    raise AssertionError(('worker did not appear', parent.returncode, output, errors))


def terminate(child):
    if child.poll() is None:
        child.kill()
    child.wait(timeout=3)


def fingerprint(root):
    result = {}
    for path in sorted(root.rglob('*')):
        stat = path.lstat()
        digest = file_digest(path) if path.is_file() and not path.is_symlink() else None
        result[str(path.relative_to(root))] = (stat.st_mode, stat.st_mtime_ns, stat.st_size, digest)
    return result


def file_digest(path):
    with path.open('rb') as file:
        return hashlib.file_digest(file, 'sha256').hexdigest()


def main():
    assert os.getuid() != 0 and os.geteuid() != 0, 'run unprivileged'
    with tempfile.TemporaryDirectory(prefix='inspection-', dir=ROOT / 'target') as directory:
        sandbox = Path(directory)
        game = sandbox / 'PRIVATE-GAME-PATH'
        game.mkdir()
        for bits in (32, 64):
            shutil.copyfile(ROOT / f'tests/fixtures/pe/pe{bits}.bin', game / f'PRIVATE-{bits}.dll')
        environment = {'HOME': str(sandbox / 'home'), 'XDG_CONFIG_HOME': str(sandbox / 'config'), 'PATH': ''}

        def command(*args):
            return [str(BINARY), *args]

        def run(*args):
            return subprocess.run(command(*args), cwd=sandbox, env=environment, capture_output=True, text=True, timeout=12)

        def inspect(*files):
            return command('inspect', 'synthetic', '--json', *[arg for file in files for arg in ('--file', file)])

        def spawn(*files):
            return subprocess.Popen(inspect(*files), cwd=sandbox, env=environment, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

        def decode(child, expected):
            output, errors = child.communicate(timeout=12)
            assert child.returncode == expected and not errors, (child.returncode, output, errors)
            assert 'PRIVATE' not in output and str(sandbox) not in output
            return json.loads(output)

        assert run('register', 'synthetic', '--path', str(game)).returncode == 0
        before = fingerprint(sandbox)
        child = spawn('PRIVATE-32.dll', 'PRIVATE-64.dll')
        output, errors = child.communicate(timeout=12)
        report = json.loads(output)
        if report['status'] == 'blocked' and report['guard']['reason'] == 'host_visibility':
            assert child.returncode == 4 and not report['files'] and not errors
            assert fingerprint(sandbox) == before
            print('PASS host visibility fails closed; live-host scenarios unavailable in this namespace.')
            return
        assert child.returncode == 3 and not errors, (child.returncode, output, errors)
        assert report['guard']['state'] == 'completed' and len(report['files']) == 2
        for item in report['files']:
            assert item['issue'] is None and item['evidence']['runtime_use'] == 'unknown'
            assert item['evidence']['imported_libraries'] == ['d3d12']
        assert 'PRIVATE' not in output and fingerprint(sandbox) == before
        print('PASS real read-only PE32/PE32+ workers, hashes, redaction and write boundaries')

        # Real descriptor workers: metadata beyond 64 MiB, a large overlay, and
        # the exact file-size boundary. Fixtures are sparse, generated locally.
        for bits, size in [(32, 96 * 1024 * 1024), (64, 1024 * 1024 * 1024)]:
            original = (ROOT / f'tests/fixtures/pe/pe{bits}.bin').read_bytes()
            header = bytearray(original[:0x200])
            section = 0x178 if bits == 32 else 0x188
            offset = 80 * 1024 * 1024
            struct.pack_into('<I', header, section + 20, offset)
            large = game / f'big-{bits}.dll'
            with large.open('wb') as file:
                file.write(header)
                file.seek(offset)
                file.write(original[0x200:])
                file.truncate(size)
                file.seek(size - 1)
                file.write(b'!')
            before = large.stat()
            expected_hash = file_digest(large)
            child = spawn(large.name)
            peak_kib = 0
            try:
                worker_pid, _ = wait_worker(child)
                deadline = time.monotonic() + 8
                while child.poll() is None:
                    assert time.monotonic() < deadline, 'large worker exceeded its wall bound'
                    try:
                        fields = Path(f'/proc/{worker_pid}/status').read_text().splitlines()
                        for field in fields:
                            if field.startswith('VmHWM:'):
                                peak_kib = max(peak_kib, int(field.split()[1]))
                    except (FileNotFoundError, ProcessLookupError):
                        pass
                    time.sleep(0.005)
                item = decode(child, 3)['files'][0]
                assert item['issue'] is None, item
                assert item['identity']['size'] == size
                assert item['sha256'] == expected_hash == file_digest(large)
                assert item['evidence']['imported_libraries'] == ['d3d12']
                assert item['evidence']['fixed_version']['file'] == [1, 2, 3, 4]
                assert 0 < peak_kib < 96 * 1024, peak_kib
                after = large.stat()
                assert (before.st_mode, before.st_mtime_ns, before.st_size) == (after.st_mode, after.st_mtime_ns, after.st_size)
                print(f'PASS PE{bits} {size // (1024 * 1024)} MiB: relocated metadata, full hash, unchanged file, worker peak {peak_kib} KiB')
            finally:
                terminate(child)

        # Bad paths and files stay partial; nothing is followed or executed.
        (game / 'link.dll').symlink_to('PRIVATE-32.dll')
        os.mkfifo(game / 'pipe.dll')
        (game / 'bad.dll').write_bytes(b'MZ truncated')
        with (game / 'large.dll').open('wb') as file:
            file.truncate(1024 * 1024 * 1024 + 1)
        child = spawn('link.dll', 'pipe.dll', 'bad.dll', 'large.dll')
        report = decode(child, 3)
        assert [item['issue'] for item in report['files']] == [
            'unreadable_or_unsafe_path', 'not_regular', 'unsupported_format', 'too_large']
        assert run('inspect', 'synthetic', '--file', '../outside.dll').returncode == 2
        print('PASS symlink, FIFO, malformed, huge and traversal inputs bounded')

        sleep = shutil.which('sleep')
        assert sleep
        target = game / 'native-game.exe'
        shutil.copyfile(sleep, target)
        target.chmod(0o700)
        unrelated = subprocess.Popen([sleep, '30'])
        try:
            decode(spawn('PRIVATE-32.dll'), 3)
        finally:
            terminate(unrelated)
        for argv, executable in [([str(target), '30'], None),
                                 (['Z:' + str(game / 'wine-game.exe').replace('/', '\\'), '30'], sleep),
                                 (['relative-game.exe', '30'], sleep)]:
            running = subprocess.Popen(argv, executable=executable, cwd=game)
            try:
                report = decode(spawn('PRIVATE-32.dll'), 4)
                assert report['guard']['reason'] == 'target_running' and not report['files']
            finally:
                terminate(running)
        print('PASS unrelated process allowed; native, Wine Z-drive and relative targets blocked')

        # Non-dumpable processes still have the real UID and basic allowlisted fields.
        script = "import ctypes,time; assert ctypes.CDLL(None).prctl(4,0,0,0,0)==0; print('ready',flush=True); time.sleep(30)"
        running = subprocess.Popen([sys.executable, '-c', script, str(game / 'non-dumpable.exe')], stdout=subprocess.PIPE, text=True)
        try:
            assert running.stdout.readline().strip() == 'ready'
            report = decode(spawn('PRIVATE-32.dll'), 4)
            assert report['guard']['reason'] == 'target_running'
            assert report['guard']['partial_insight_processes'] >= 1
        finally:
            terminate(running)
        print('PASS non-dumpable same-user target detected with partial symlink insight')

        slow = game / 'slow.dll'
        shutil.copyfile(game / 'PRIVATE-64.dll', slow)
        with slow.open('ab') as file:
            file.truncate(96 * 1024 * 1024)
        # Watch only the second selected file, to verify it is never opened after abort.
        libc = ctypes.CDLL(None, use_errno=True)
        watch = libc.inotify_init1(os.O_NONBLOCK | os.O_CLOEXEC)
        assert watch >= 0
        assert libc.inotify_add_watch(watch, os.fsencode(game / 'PRIVATE-32.dll'), 0x20) >= 0  # IN_OPEN
        child = spawn('slow.dll', 'PRIVATE-32.dll')
        running = None
        try:
            worker_pid, worker_start = wait_worker(child)
            # Keep an admitted job in flight independently of hashing speed.
            # Cancellation must kill/reap even a suspended worker, and no later
            # file may open after the guard detects startup.
            os.kill(worker_pid, signal.SIGSTOP)
            observed = time.monotonic()
            running = subprocess.Popen([str(target), '30'])
            report = decode(child, 5)
            latency = time.monotonic() - observed
            assert latency < 1, latency
            assert report['guard']['state'] == 'aborted' and report['guard']['reason'] == 'target_running'
            assert len(report['files']) == 1 and report['files'][0]['issue'] == 'cancelled'
            assert process(worker_pid) is None or process(worker_pid)[2] != worker_start
            try:
                events = os.read(watch, 4096)
            except BlockingIOError:
                events = b''
            assert not events, 'a later selection was opened after startup'
            print(f'PASS detected startup aborts suspended large worker and prevents later opens ({latency * 1000:.0f} ms from spawn)')
        finally:
            os.close(watch)
            terminate(child)
            if running:
                terminate(running)

        child = spawn('slow.dll')
        try:
            wait_worker(child)
            with slow.open('r+b') as file:
                file.seek(-1, os.SEEK_END)
                file.write(b'x')
            report = decode(child, 3)
            assert report['files'][0]['issue'] == 'changed', report
            assert report['files'][0]['evidence'] is None
        finally:
            terminate(child)
        print('PASS changing file invalidates evidence')

        child = spawn('slow.dll')
        try:
            wait_worker(child)
            slow.rename(game / 'replaced.dll')
            shutil.copyfile(game / 'PRIVATE-64.dll', slow)
            report = decode(child, 3)
            assert report['files'][0]['issue'] == 'changed', report
        finally:
            terminate(child)
        print('PASS replaced directory entry invalidates evidence')

        child = spawn('replaced.dll')
        try:
            worker_pid, worker_start = wait_worker(child)
            observed = time.monotonic()
            child.send_signal(signal.SIGKILL)
            child.wait(timeout=3)
            while time.monotonic() - observed < 1:
                metadata = process(worker_pid)
                if metadata is None or metadata[2] != worker_start or metadata[0] == b'Z':
                    break
                time.sleep(0.005)
            else:
                raise AssertionError('worker survived supervisor death')
            print('PASS worker terminates when supervisor dies')
        finally:
            terminate(child)

        # Offline operation in a user-owned network namespace, where supported.
        unshare = shutil.which('unshare')
        if unshare:
            probe = subprocess.run([unshare, '-Urn', '--', '/usr/bin/true'], capture_output=True, timeout=5)
            if probe.returncode == 0:
                result = subprocess.run([unshare, '-Urn', '--', str(BINARY), 'check', 'synthetic', '--json'], env=environment, capture_output=True, text=True, timeout=8)
                assert result.returncode == 3 and not result.stderr
                print('PASS stored assessment in network-less user namespace (guard rejects mapped root)')
                result = subprocess.run([unshare, '--user', '--map-current-user', '--net', '--',
                                         *inspect('PRIVATE-64.dll')], env=environment, capture_output=True, text=True, timeout=8)
                assert result.returncode == 3 and not result.stderr, (result.returncode, result.stdout, result.stderr)
                assert json.loads(result.stdout)['files'][0]['evidence']['format'] == 'pe32_plus'
                print('PASS guarded inspection without a network in a non-root user namespace')
            else:
                print('SKIP network namespace unavailable; runtime contains no network client')
    print('Inspection lifecycle verification passed (synthetic targets; real launcher chains unverified).')


if __name__ == '__main__':
    main()
