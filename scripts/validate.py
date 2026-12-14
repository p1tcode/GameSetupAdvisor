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
    "tests/test_desktop_driver.py",
    "tests/test_desktop_install.py",
    "tests/test_release_package.py",
]


def resolve_desktop_binary():
    raw_target = os.environ.get("CARGO_TARGET_DIR")
    if raw_target:
        target_dir = Path(raw_target)
        if not target_dir.is_absolute():
            target_dir = ROOT / target_dir
    else:
        target_dir = ROOT / "target"
    binary = target_dir / "debug" / "gsadvisor-desktop"
    if binary.is_file() and os.access(binary, os.X_OK):
        return binary
    raise FileNotFoundError(str(binary))


def run_unittest_files(paths):
    for path in paths:
        run([sys.executable, "-I", "-B", "-m", "unittest", "discover", "-s", "tests", "-p", Path(path).name])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--group",
        choices=("all", "code", "fast", "dependencies", "lsp"),
        default="all",
        help="Run every check (default), full code checks, fast CI checks, dependency checks, or LSP diagnostics.",
    )
    parser.add_argument(
        "--lsp",
        action="store_true",
        help="Also run slow rust-analyzer LSP diagnostics (scripts/check_rust_lsp.py and tests/test_rust_lsp.py).",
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
            run_unittest_files(FAST_PYTHON_TESTS)
            run(["appstreamcli", "validate", "--pedantic", "--no-net", "--strict", "data/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml"])
            run([sys.executable, "-I", "-B", str(ROOT / "scripts/generate_pe_fixtures.py"), "--check"])

        if arguments.group in ("all", "code"):
            run(["cargo", "fmt-check"])
            run(["cargo", "check", "--locked", "--workspace", "--no-default-features"])
            run(["cargo", "clippy", "--locked", "--workspace", "--no-default-features", "--all-targets", "--", "-D", "warnings"])
            run(["cargo", "check-all"])
            run(["cargo", "lint"])
            run(["cargo", "test-all"])
            gtk_env = {k: v for k, v in os.environ.items() if k != "WAYLAND_DISPLAY"}
            gtk_env.update(
                {
                    "GTK_A11Y": "none",
                    "GSK_RENDERER": "cairo",
                    "LIBGL_ALWAYS_SOFTWARE": "1",
                }
            )
            run([
                "xvfb-run", "-a", "-s", "-screen 0 1280x900x24 +extension RANDR -nolisten tcp",
                "cargo", "test", "--locked", "--workspace", "--all-features", "--", "--ignored", "--test-threads=1",
            ], environment=gtk_env)
            run(["cargo", "build", "--locked", "--workspace", "--all-features", "--bins"])
            run([sys.executable, "-I", "-B", str(ROOT / "scripts/generate_schemas.py"), "--check", "--skip-build"])
            code_python_tests = sorted(
                path.relative_to(ROOT).as_posix()
                for path in (ROOT / "tests").glob("test_*.py")
                if path.name != "test_rust_lsp.py"
            )
            run_unittest_files(code_python_tests)
            desktop_binary = resolve_desktop_binary()
            for suite in ("tracer", "guard"):
                run([
                    sys.executable, "-I", "-B", str(ROOT / "scripts/check_desktop.py"),
                    "--suite", suite, "--backend", "x11", "--binary", str(desktop_binary),
                ])
            run(["appstreamcli", "validate", "--pedantic", "--no-net", "--strict", "data/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml"])
            environment = os.environ.copy()
            environment["RUSTDOCFLAGS"] = (
                environment.get("RUSTDOCFLAGS", "") + " -D warnings"
            ).strip()
            run(["cargo", "doc-check"], environment=environment)
            run([sys.executable, "-I", "-B", str(ROOT / "scripts/generate_pe_fixtures.py"), "--check"])
            run([sys.executable, "-I", "-B", str(ROOT / "scripts/generate_docs.py"), "--check"])

        if arguments.group == "lsp" or arguments.lsp:
            run_unittest_files(["tests/test_rust_lsp.py"])
            run([sys.executable, "-I", "-B", str(ROOT / "scripts/check_rust_lsp.py")])

        if arguments.group in ("all", "dependencies"):
            run(["cargo", "deny", "--locked", "check"])
            run(["cargo", "deny", "--locked", "--config", "deny.toml", "check"], directory=ROOT / "fuzz")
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
