#!/usr/bin/env python3
"""Regenerate or verify versioned report schemas from the local gsadvisor CLI."""
import argparse
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent

SCHEMAS = (
    ("report-v1.json", []),
    ("inspection-v1.json", ["--inspection"]),
    ("automatic-v3.json", ["--automatic"]),
    ("discovery-v1.json", ["--discovery"]),
    ("snapshot-v1.json", ["--snapshot"]),
    ("comparison-v1.json", ["--comparison"]),
    ("reassessment-v1.json", ["--reassessment"]),
)


def resolve_target_dir():
    raw_target = os.environ.get("CARGO_TARGET_DIR")
    if raw_target:
        target_dir = Path(raw_target)
        if not target_dir.is_absolute():
            target_dir = ROOT / target_dir
        return target_dir
    return ROOT / "target"


def resolve_gsadvisor_binary(*, skip_build=False):
    target_dir = resolve_target_dir()
    if not skip_build:
        subprocess.run(
            ["cargo", "build", "--locked", "-p", "gsa-cli", "--bin", "gsadvisor"],
            cwd=ROOT,
            check=True,
        )
        return target_dir / "debug" / "gsadvisor"
    candidates = [
        target_dir / profile / "gsadvisor"
        for profile in ("debug", "release")
        if (target_dir / profile / "gsadvisor").is_file()
        and os.access(target_dir / profile / "gsadvisor", os.X_OK)
    ]
    if candidates:
        return max(candidates, key=lambda path: path.stat().st_mtime_ns)
    raise FileNotFoundError(
        f"No built gsadvisor binary found under {target_dir}; run without --skip-build first."
    )


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="Verify committed schemas match CLI output without modifying files",
    )
    parser.add_argument(
        "--skip-build",
        action="store_true",
        help="Use the newest already-built local gsadvisor binary instead of running cargo build",
    )
    args = parser.parse_args(argv)

    gsadvisor = resolve_gsadvisor_binary(skip_build=args.skip_build)
    stale = []
    for name, flags in SCHEMAS:
        output = subprocess.check_output([str(gsadvisor), "schema", *flags], cwd=ROOT)
        dest = ROOT / "schemas" / name
        if args.check:
            current = dest.read_bytes() if dest.is_file() else None
            if current != output:
                stale.append(name)
        else:
            dest.write_bytes(output)

    if stale:
        print(
            "Out-of-date schemas: "
            + ", ".join(stale)
            + ". Run `python3 scripts/generate_schemas.py` to update.",
            file=sys.stderr,
        )
        return 1
    if args.check:
        print(f"Committed schemas are up to date ({len(SCHEMAS)} files).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
