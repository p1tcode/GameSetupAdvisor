#!/usr/bin/env python3
"""Regenerate versioned report schemas from the freshly built local CLI."""
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parent.parent
for name, flags in [('report-v1.json', []), ('inspection-v1.json', ['--inspection']),
                    ('automatic-v1.json', ['--automatic']), ('discovery-v1.json', ['--discovery'])]:
    output = subprocess.check_output([str(ROOT / 'target/debug/gsadvisor'), 'schema', *flags])
    (ROOT / 'schemas' / name).write_bytes(output)
