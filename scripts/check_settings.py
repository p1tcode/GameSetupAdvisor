#!/usr/bin/env python3
"""Exercise settings through the real CLI using isolated synthetic registrations."""

import json
from pathlib import Path
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parent.parent
BINARY = ROOT / "target/debug/gsadvisor"


def main():
    toggle = "proton_vkd3d_low_latency"
    offset = "vkd3d_low_latency_offset"
    boolean = lambda value: {"kind": "boolean", "value": value}
    integer = lambda value: {"kind": "integer", "value": value}
    unknown = {"kind": "unknown"}
    cases = [
        ("unspecified", [], toggle, None),
        ("disabled", ["--env", "PROTON_VKD3D_LOWLATENCY=0"], toggle, boolean(False)),
        ("enabled", ["--launch-options", "PROTON_VKD3D_LOWLATENCY=1 %command%"], toggle, boolean(True)),
        ("override", ["--env", "PROTON_VKD3D_LOWLATENCY=1", "--launch-options", "PROTON_VKD3D_LOWLATENCY=0 %command%"], toggle, boolean(False)),
        ("last-assignment", ["--launch-options", "PROTON_VKD3D_LOWLATENCY=0 PROTON_VKD3D_LOWLATENCY=1 %command%"], toggle, boolean(True)),
        ("quoted-value", ["--launch-options", "PROTON_VKD3D_LOWLATENCY='1' %command%"], toggle, boolean(True)),
        ("quoted-name", ["--launch-options", "'PROTON_VKD3D_LOWLATENCY=1' %command%"], toggle, unknown),
        ("wrapper", ["--launch-options", "gamemoderun PROTON_VKD3D_LOWLATENCY=1 %command%"], toggle, unknown),
        ("dynamic", ["--launch-options", "PROTON_VKD3D_LOWLATENCY=$(touch SHOULD_NOT_EXIST) %command%"], toggle, unknown),
        ("invalid-toggle", ["--env", "PROTON_VKD3D_LOWLATENCY=maybe"], toggle, unknown),
        ("compat-draft", ["--env", "STEAM_COMPAT_CONFIG=vkd3dlowlatency"], toggle, None),
        *[(f"offset-{value}", ["--env", f"VKD3D_LOW_LATENCY_OFFSET={value}"], offset, integer(value)) for value in (-1, 0, 100, 500, 501)],
        ("fg-disabled", ["--env", "PROTON_VKD3D_LOWLATENCY=1", "--frame-generation", "disabled"], toggle, boolean(True)),
        ("fg-dlss", ["--env", "PROTON_VKD3D_LOWLATENCY=1", "--frame-generation", "dlss"], toggle, boolean(True)),
    ]
    with tempfile.TemporaryDirectory(prefix="settings-matrix-", dir=ROOT / "target") as directory:
        sandbox = Path(directory)
        environment = {"HOME": str(sandbox / "home"), "XDG_CONFIG_HOME": str(sandbox / "config"), "PATH": ""}
        for name, options, setting, expected in cases:
            def run(arguments):
                return subprocess.run([str(BINARY), *arguments], cwd=sandbox, env=environment,
                                      capture_output=True, text=True, timeout=10)
            registered = run(["register", name, "--path", "/synthetic/games/settings-matrix", *options])
            assert registered.returncode == 0, (name, registered.stderr)
            checked = run(["check", name, "--json"])
            assert checked.returncode == 3 and not checked.stderr, (name, checked.stderr)
            report = json.loads(checked.stdout)
            result = next(item for item in report["settings"] if item["setting"] == setting)
            assert result["configured"]["value"] == expected, (name, result)
            assert report["status"] == "partial"
            assert all(item["recommendation"] == "insufficient_basis"
                       for item in report["settings"])
            assert sum(item['review_status'] == 'draft' for item in report['settings']) == 3
            reviewed = next(item for item in report['settings'] if item['review_status'] == 'source_verified')
            assert reviewed['reasons'] == (['launch_unclear'] if report['facts']['diagnostics'] else ['version_unknown'])
            assert report["facts"]["features"]["observed_low_latency"]["value"] is None
            assert not (sandbox / "SHOULD_NOT_EXIST").exists()
            print(f"PASS {name}: configured={json.dumps(expected, separators=(',', ':'))}; draft advice withheld")
    print(f"Settings verification passed ({len(cases)} CLI scenarios; stored facts only).")


if __name__ == "__main__":
    main()
