#!/usr/bin/env python3
"""Regenerate versioned report schemas from the freshly built local CLI."""
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parent.parent


def resolve_gsadvisor_binary():
    raw_target = os.environ.get("CARGO_TARGET_DIR")
    if raw_target:
        target_dir = Path(raw_target)
        if not target_dir.is_absolute():
            target_dir = ROOT / target_dir
    else:
        target_dir = ROOT / "target"
    for profile in ("debug", "release"):
        candidate = target_dir / profile / "gsadvisor"
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return candidate
    return target_dir / "debug" / "gsadvisor"


gsadvisor = resolve_gsadvisor_binary()
for name, flags in [
    ("report-v1.json", []),
    ("inspection-v1.json", ["--inspection"]),
    ("automatic-v3.json", ["--automatic"]),
    ("discovery-v1.json", ["--discovery"]),
    ("snapshot-v1.json", ["--snapshot"]),
    ("comparison-v1.json", ["--comparison"]),
    ("reassessment-v1.json", ["--reassessment"]),
]:
    output = subprocess.check_output([str(gsadvisor), "schema", *flags])
    (ROOT / "schemas" / name).write_bytes(output)
