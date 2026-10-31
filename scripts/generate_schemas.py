#!/usr/bin/env python3
"""Regenerate versioned report schemas from the freshly built local CLI."""
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parent.parent
for name, flags in [('report-v1.json', []), ('inspection-v1.json', ['--inspection']),
                    ('automatic-v2.json', ['--automatic']), ('discovery-v1.json', ['--discovery']),
                    ('snapshot-v1.json', ['--snapshot']), ('comparison-v1.json', ['--comparison']),
                    ('reassessment-v1.json', ['--reassessment'])]:
    output = subprocess.check_output([str(ROOT / 'target/debug/gsadvisor'), 'schema', *flags])
    (ROOT / 'schemas' / name).write_bytes(output)
