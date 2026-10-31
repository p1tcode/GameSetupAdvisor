#!/usr/bin/env python3
"""Smoke-test every currently available CLI operation without elevation."""

import os
import json
from pathlib import Path
import subprocess
import tempfile


def main():
    if os.geteuid() == 0:
        raise SystemExit("Run this check as a non-root user.")
    status = Path("/proc/self/status").read_text()
    effective = next(line.split()[1] for line in status.splitlines() if line.startswith("CapEff:"))
    if int(effective, 16) != 0:
        raise SystemExit("Effective capabilities must be empty.")

    root = Path(__file__).resolve().parent.parent
    target = root / "target"
    with tempfile.TemporaryDirectory(prefix="unprivileged-", dir=target) as directory:
        sandbox = Path(directory)
        game = sandbox / 'game'
        game.mkdir()
        traps = sandbox / "bin"
        traps.mkdir()
        for name in ("sudo", "pkexec", "su"):
            trap = traps / name
            trap.write_text('#!/bin/sh\nprintf "attempted\\n" >> "$ELEVATION_MARKER"\nexit 99\n')
            trap.chmod(0o755)

        environment = os.environ.copy()
        environment.update({
            "PATH": str(traps),
            "HOME": str(sandbox / "home"),
            "XDG_CONFIG_HOME": str(sandbox / "config"),
            "XDG_DATA_HOME": str(sandbox / "data"),
            "XDG_STATE_HOME": str(sandbox / "state"),
            "XDG_CACHE_HOME": str(sandbox / "cache"),
            "ELEVATION_MARKER": str(sandbox / "elevation-attempted"),
        })
        before = sorted(path.relative_to(sandbox) for path in sandbox.rglob("*"))
        for binary in ("gamesetupadvisor", "gsadvisor"):
            for arguments, expected in (
                (["--help"], 0), (["--version"], 0), (["-V"], 0), ([], 2),
                (["list", "--json"], 0), (["schema"], 0),
                (["check", "missing", "--json"], 2),
                (["snapshot", "list", "--json"], 0),
                (["snapshot", "show", "invalid"], 2),
                (["schema", "--snapshot"], 0), (["schema", "--comparison"], 0),
                (["schema", "--reassessment"], 0),
            ):
                result = subprocess.run(
                    [str(target / "debug" / binary), *arguments],
                    cwd=sandbox, env=environment, capture_output=True, timeout=10,
                )
                if result.returncode != expected:
                    raise SystemExit(f"Unexpected exit code for {binary} {arguments}: {result.returncode}")
                if expected == 0 and result.stderr:
                    raise SystemExit(f"Unexpected stderr for {binary} {arguments}")
        after = sorted(path.relative_to(sandbox) for path in sandbox.rglob("*"))
        if before != after:
            raise SystemExit("CLI smoke run wrote files or attempted elevation.")
        for binary in ("gamesetupadvisor", "gsadvisor"):
            executable = str(target / "debug" / binary)
            result = subprocess.run(
                [executable, "register", binary, "--path", "/synthetic/unread/game",
                 "--env", "API_TOKEN=synthetic-secret", "--env", "PROTON_USE_WINED3D=0"],
                cwd=sandbox, env=environment, capture_output=True, timeout=10,
            )
            if result.returncode != 0:
                raise SystemExit(f"Unprivileged registration failed for {binary}")
            registration = sandbox / "config/gamesetupadvisor/registrations" / f"{binary}.default.json"
            original = registration.read_bytes()
            if b"synthetic-secret" in original or registration.stat().st_mode & 0o777 != 0o600:
                raise SystemExit("Registration privacy check failed.")
            for format_args in ([], ["--json"]):
                result = subprocess.run(
                    [executable, "check", binary, *format_args],
                    cwd=sandbox, env=environment, capture_output=True, timeout=10,
                )
                if result.returncode != 3 or result.stderr:
                    raise SystemExit(f"Expected a partial draft-rule report for {binary}")
                if b"synthetic-secret" in result.stdout or b"/synthetic/unread/game" in result.stdout:
                    raise SystemExit("Report redaction failed.")
                if format_args and json.loads(result.stdout)["status"] != "partial":
                    raise SystemExit("Incorrect JSON analysis status.")
            if registration.read_bytes() != original:
                raise SystemExit("Read-only assessment changed its registration.")
            def history_run(*args):
                return subprocess.run([executable, *args], cwd=sandbox, env=environment,
                                      capture_output=True, timeout=20)
            label = 'history-' + binary
            assert history_run('register', label, '--path', str(game)).returncode == 0
            discovery = json.loads(history_run('discover', '--json').stdout)
            key = next(g['key'] for g in discovery['games'] if g['title'] == label + ' (default)')
            saved = history_run('snapshot', 'save', key, '--json')
            assert saved.returncode in (3, 4) and not saved.stderr
            snapshot = json.loads(saved.stdout)
            snapshot_id = snapshot['id']
            assert str(game).encode() not in saved.stdout
            for args, code in [
                (['show', snapshot_id, '--json'], 0),
                (['compare', snapshot_id, snapshot_id, '--json'], 0),
                (['mark', snapshot_id, 'worked-well', '--json'], 0),
                (['reassess', snapshot_id, '--json'], 3),
            ]:
                result = history_run('snapshot', *args)
                assert result.returncode == code and not result.stderr
        for path in sandbox.rglob("*"):
            relative = path.relative_to(sandbox)
            if relative not in before and relative.parts[0] not in ('config', 'data', 'state'):
                raise SystemExit("CLI wrote outside its own XDG areas.")
    print("Unprivileged CLI smoke checks passed (UID != 0, CapEff = 0).")


if __name__ == "__main__":
    main()
