#!/usr/bin/env python3
"""Request actual rust-analyzer LSP diagnostics, including the desktop feature."""
import argparse
import json
import os
from pathlib import Path
import select
import signal
import subprocess
import sys
import tempfile
import time
import tomllib

ROOT = Path(__file__).resolve().parent.parent


class LspError(Exception):
    pass


class Client:
    def __init__(self, root, config, log, timeout):
        self.config = config
        self.deadline = time.monotonic() + timeout
        self.buffer = bytearray()
        self.sequence = 0
        self.status = None
        self.process = subprocess.Popen(['rust-analyzer'], cwd=root, stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, stderr=log,
                                        start_new_session=True)

    def send(self, message):
        payload = json.dumps(dict(jsonrpc='2.0', **message)).encode()
        self.process.stdin.write(f'Content-Length: {len(payload)}\r\n\r\n'.encode() + payload)
        self.process.stdin.flush()

    def notify(self, method, params):
        self.send(dict(method=method, params=params))

    def read(self):
        while True:
            remaining = self.deadline - time.monotonic()
            if remaining <= 0:
                raise LspError('rust-analyzer timed out; diagnostics are incomplete')
            end = self.buffer.find(b'\r\n\r\n')
            if end < 0 and len(self.buffer) > 8192:
                raise LspError('Invalid LSP header')
            if end >= 0:
                headers = dict(line.split(b':', 1) for line in bytes(self.buffer[:end]).split(b'\r\n'))
                length = int(headers[b'Content-Length'].strip())
                if not 0 <= length <= 32 * 1024 * 1024:
                    raise LspError('Invalid LSP message length')
                if len(self.buffer) >= end + 4 + length:
                    message = json.loads(self.buffer[end + 4:end + 4 + length])
                    del self.buffer[:end + 4 + length]
                    return message
            if not select.select([self.process.stdout], [], [], remaining)[0]:
                continue
            chunk = os.read(self.process.stdout.fileno(), 65536)
            if not chunk:
                raise LspError('rust-analyzer exited before completing diagnostics')
            self.buffer.extend(chunk)

    def dispatch(self, message):
        method, params = message.get('method'), message.get('params', {})
        if 'id' in message:
            if method == 'workspace/configuration':
                result = []
                for item in params['items']:
                    value = self.config
                    section = item.get('section', '').removeprefix('rust-analyzer').strip('.')
                    for key in section.split('.') if section else []:
                        value = value.get(key, {})
                    result.append(value)
            elif method in ('window/workDoneProgress/create', 'client/registerCapability',
                            'workspace/diagnostic/refresh'):
                result = None
            else:
                raise LspError(f'Unsupported server request: {method}')
            self.send(dict(id=message['id'], result=result))
        elif method == 'experimental/serverStatus':
            self.status = params
        elif method == 'window/showMessage' and params.get('type') == 1:
            raise LspError(params['message'])

    def request(self, method, params):
        # LSP 3.17 document diagnostics allow ServerCancelled with retriggerRequest.
        # Retry only this response, within the original deadline; never count a
        # cancelled request as an empty successful diagnostic report.
        for attempt in range(4):
            if time.monotonic() >= self.deadline:
                raise LspError('rust-analyzer timed out; diagnostics are incomplete')
            self.sequence += 1
            identifier = self.sequence
            self.send(dict(id=identifier, method=method, params=params))
            while True:
                message = self.read()
                if message.get('id') == identifier and 'method' not in message:
                    error = message.get('error')
                    if error is None:
                        return message['result']
                    data = error.get('data')
                    retrigger = (data is None or
                                 isinstance(data, dict) and data.get('retriggerRequest') is True)
                    if (method == 'textDocument/diagnostic' and error.get('code') == -32802
                            and retrigger and attempt < 3):
                        time.sleep(min(0.05 * (attempt + 1),
                                       max(0, self.deadline - time.monotonic())))
                        break
                    raise LspError(f"{method}: {error}")
                self.dispatch(message)

    def ready(self):
        while not (self.status and self.status.get('quiescent')):
            self.dispatch(self.read())
        if self.status['health'] != 'ok':
            raise LspError(self.status.get('message', 'Language server is not fully functional'))

    def close(self):
        # Until wait(), this owned process/group cannot be recycled, even on EOF.
        if self.process.returncode is None:
            try:
                os.killpg(self.process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            self.process.wait(timeout=5)
        self.process.stdin.close()
        self.process.stdout.close()


def check(root, files, timeout):
    config = tomllib.loads((root / 'rust-analyzer.toml').read_text())
    if config.get('cargo', {}).get('features') != 'all':
        raise LspError('LSP validation requires cargo.features = "all"')
    # Clippy remains a separate strict gate. The LSP request returns native
    # diagnostics; do not run a second background Cargo check at the same time.
    config['checkOnSave'] = False
    config['cachePriming'] = {'enable': False}
    with tempfile.TemporaryFile() as log:
        client = Client(root, config, log, timeout)
        try:
            initialized = client.request('initialize', dict(
                processId=os.getpid(), rootUri=root.as_uri(),
                workspaceFolders=[dict(uri=root.as_uri(), name=root.name)],
                clientInfo=dict(name='GameSetupAdvisor validation'),
                capabilities=dict(
                    workspace=dict(configuration=True), window=dict(workDoneProgress=True),
                    textDocument=dict(diagnostic=dict(relatedDocumentSupport=False)),
                    experimental=dict(serverStatusNotification=True)),
                initializationOptions=config))
            if not initialized['capabilities'].get('diagnosticProvider'):
                raise LspError('This rust-analyzer does not support LSP diagnostic requests')
            client.notify('initialized', {})
            client.ready()
            print(f'Rust LSP ready; checking {len(files)} files with all Cargo features.', flush=True)
            failures = 0
            for path in files:
                document = dict(uri=path.as_uri())
                client.notify('textDocument/didOpen', dict(textDocument=dict(
                    **document, languageId='rust', version=1, text=path.read_text())))
                report = client.request('textDocument/diagnostic', dict(textDocument=document))
                if report.get('kind') != 'full' or 'items' not in report:
                    raise LspError(f'Incomplete diagnostic report: {path.relative_to(root)}')
                for diagnostic in report['items']:
                    if diagnostic.get('severity', 1) <= 2 or diagnostic.get('code') == 'unlinked-file':
                        failures += 1
                        line = diagnostic['range']['start']['line'] + 1
                        print(f"{path.relative_to(root)}:{line}: {diagnostic.get('code', 'diagnostic')}: "
                              f"{diagnostic['message']}", flush=True)
                client.notify('textDocument/didClose', dict(textDocument=document))
            client.ready()
            client.request('shutdown', None)
            client.notify('exit', None)
            if client.process.wait(timeout=10) != 0:
                raise LspError('Language server did not shut down cleanly')
            print(f'Rust LSP: {len(files)} files checked; {failures} errors/warnings.')
            return 1 if failures else 0
        except Exception:
            log.seek(0)
            sys.stderr.write(log.read(16000).decode(errors='replace'))
            raise
        finally:
            client.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('files', nargs='*', help='Rust files relative to the project; default: crates, src, and tests')
    parser.add_argument('--root', type=Path, default=ROOT)
    parser.add_argument('--timeout', type=float, default=180)
    args = parser.parse_args()
    root = args.root.resolve()
    files = sorted({(root / path).resolve() for path in args.files} if args.files else
                   {path.resolve() for folder in ('crates', 'src', 'tests') for path in (root / folder).rglob('*.rs')})
    if not files or any(not p.is_file() or not p.is_relative_to(root) or p.suffix != '.rs' for p in files):
        parser.error('Provide existing Rust files inside the project')
    try:
        return check(root, files, args.timeout)
    except (LspError, OSError, ValueError, KeyError, subprocess.TimeoutExpired) as error:
        print(f'Rust LSP validation failed: {error}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(main())
