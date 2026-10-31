#!/usr/bin/env python3
"""Smoke-test every currently available CLI operation without elevation."""

import os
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
            for arguments, expected in ((["--help"], 0), (["--version"], 0), (["-V"], 0), ([], 2)):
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
    print("Unprivileged CLI smoke checks passed (UID != 0, CapEff = 0).")


if __name__ == "__main__":
    main()
