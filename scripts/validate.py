#!/usr/bin/env python3
"""Run the same quality gates locally and in CI, failing on the first error."""

import argparse
import os
from pathlib import Path
import shlex
import subprocess
import sys


ROOT = Path(__file__).resolve().parent.parent


def run(arguments, *, environment=None, directory=ROOT):
    print("+ " + shlex.join(arguments), flush=True)
    if os.environ.get("GITHUB_ACTIONS") == "true":
        proc = subprocess.Popen(
            arguments,
            cwd=directory,
            env=environment,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        tail = []
        assert proc.stdout is not None
        for line in proc.stdout:
            sys.stdout.write(line)
            sys.stdout.flush()
            tail.append(line.rstrip("\r\n"))
            if len(tail) > 40:
                tail.pop(0)
        rc = proc.wait()
        if rc != 0:
            summary = " | ".join(
                line for line in tail
                if any(k in line for k in ("FAILED", "panicked at", "error:", "error[", "FAIL:", "ERROR:", "assertion"))
            )[:500]
            if summary:
                print(f"::error::{summary}", flush=True)
            raise subprocess.CalledProcessError(rc, arguments)
        return
    subprocess.run(arguments, cwd=directory, env=environment, check=True)


FAST_PYTHON_TESTS = [
    "tests/test_appimage_package.py",
    "tests/test_collection_progress.py",
    "tests/test_desktop_driver.py",
    "tests/test_desktop_install.py",
    "tests/test_release_package.py",
    "tests/test_rust_lsp.py",
    "tests/test_shared_dispatch.py",
    "tests/test_wayland_publication.py",
    "tests/test_workspace_contract.py",
    "tests/test_workspace_projection.py",
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--group",
        choices=("all", "code", "fast", "dependencies"),
        default="all",
        help="Run every check (default), full code checks, fast CI checks, or dependency checks.",
    )
    arguments = parser.parse_args()

    try:
        if arguments.group in ("all", "dependencies"):
            available = subprocess.run(
                ["cargo", "deny", "--version"],
                cwd=ROOT, capture_output=True, text=True,
            )
            if available.returncode != 0:
                print(
                    "cargo-deny is required. Install it with:\n"
                    "  cargo install cargo-deny --version 0.20.2 --locked",
                    file=sys.stderr,
                )
                return 1

        if arguments.group == "fast":
            run(["cargo", "fmt-check"])
            run(["cargo", "lint"])
            run(["cargo", "test-all"])
            run([sys.executable, "-B", "-m", "unittest", *FAST_PYTHON_TESTS])
            run(["appstreamcli", "validate", "--no-net", "data/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml"])
            run([sys.executable, str(ROOT / "scripts/generate_pe_fixtures.py"), "--check"])

        if arguments.group in ("all", "code"):
            run(["cargo", "fmt-check"])
            run(["cargo", "check-all"])
            run(["cargo", "lint"])
            run([sys.executable, str(ROOT / "scripts/check_rust_lsp.py")])
            run(["cargo", "test-all"])
            run(["cargo", "build", "--locked", "--workspace", "--all-features", "--bins"])
            run([sys.executable, "-I", "-B", "-m", "unittest", "discover", "-s", "tests", "-p", "test_*.py"])
            run(["appstreamcli", "validate", "--no-net", "data/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml"])
            environment = os.environ.copy()
            environment["RUSTDOCFLAGS"] = (
                environment.get("RUSTDOCFLAGS", "") + " -D warnings"
            ).strip()
            run(["cargo", "doc-check"], environment=environment)
            run([sys.executable, str(ROOT / "scripts/check_unprivileged.py")])
            run([sys.executable, str(ROOT / "scripts/generate_pe_fixtures.py"), "--check"])
            run([sys.executable, str(ROOT / "scripts/check_settings.py")])
            run([sys.executable, str(ROOT / "scripts/check_inspection.py")])
            run([sys.executable, str(ROOT / "scripts/check_collection.py")])

        if arguments.group in ("all", "dependencies"):
            run(["cargo", "deny", "--locked", "check"])
            run(["cargo", "deny", "--locked", "--config", "../deny.toml", "check"], directory=ROOT / "fuzz")
    except FileNotFoundError as error:
        print(f"Required development tool is unavailable: {error.filename}", file=sys.stderr)
        return 1
    except subprocess.CalledProcessError as error:
        print(f"Validation failed: {shlex.join(error.cmd)}", file=sys.stderr)
        return error.returncode if error.returncode > 0 else 1
    except KeyboardInterrupt:
        return 130

    print(f"Validation passed ({arguments.group}).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
