#!/usr/bin/env python3
"""Emit concise GitHub Actions ::error:: annotations from test logs (capped at 10)."""

from __future__ import annotations

import argparse
import pathlib
import re
import sys

CARGO_FAILURE_RE = re.compile(
    r"---- ([^\n]+) stdout ----\n(.*?)(?=\n---- |\nfailures:\n|\Z)",
    re.S,
)
UNITTEST_ERROR_RE = re.compile(
    r"^(?:FAIL:|ERROR:|AssertionError:|TimeoutError:|RuntimeError:|LookupError:).*"
)
MAX_ANNOTATIONS = 10


def extract_cargo(text: str) -> list[str]:
    out: list[str] = []
    for match in CARGO_FAILURE_RE.finditer(text):
        test_name = match.group(1).strip()
        body = " | ".join(line.strip() for line in match.group(2).splitlines() if line.strip())
        out.append(f"{test_name} => {body[:350]}")
        if len(out) >= MAX_ANNOTATIONS:
            break
    return out


def extract_unittest(text: str) -> list[str]:
    out: list[str] = []
    for line in text.splitlines():
        if UNITTEST_ERROR_RE.search(line):
            out.append(line.strip()[:350])
            if len(out) >= MAX_ANNOTATIONS:
                break
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log_path", type=pathlib.Path)
    parser.add_argument("--mode", choices=("cargo", "unittest"), default="cargo")
    args = parser.parse_args()

    text = args.log_path.read_text(encoding="utf-8", errors="replace")
    items = extract_cargo(text) if args.mode == "cargo" else extract_unittest(text)
    for item in items:
        print(f"::error::{item}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
