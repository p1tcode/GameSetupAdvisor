#!/usr/bin/env python3
"""Create a deterministic Linux desktop/CLI archive from a locked release build."""

import argparse
import gzip
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile
import tomllib


ROOT = Path(__file__).resolve().parent.parent
_COMMON_SPEC = importlib.util.spec_from_file_location(
    "package_common", Path(__file__).resolve().with_name("package_common.py")
)
assert _COMMON_SPEC is not None and _COMMON_SPEC.loader is not None
_COMMON = importlib.util.module_from_spec(_COMMON_SPEC)
_COMMON_SPEC.loader.exec_module(_COMMON)

APP_ID = _COMMON.APP_ID
BINARIES = _COMMON.BINARIES
ICON_SIZES = _COMMON.ICON_SIZES
ASSETS = (
    f"data/applications/{APP_ID}.desktop.in",
    f"data/icons/{APP_ID}.svg",
    f"data/icons/{APP_ID}-symbolic.svg",
    *(f"data/icons/{size}x{size}/{APP_ID}.png" for size in ICON_SIZES),
    f"data/metainfo/{APP_ID}.metainfo.xml",
)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def read_regular(path, maximum=512 * 1024 * 1024):
    return _COMMON.read_regular(path, maximum, context="package input", name_only=True)


elf_architecture = _COMMON.elf_architecture


def runtime_requirements(binary):
    text = subprocess.check_output(["readelf", "--dynamic", "--version-info", str(binary)],
                                   text=True, env={**os.environ, "LC_ALL": "C"})
    return {
        "shared_libraries": sorted(set(re.findall(r"Shared library: \[([^\]\n]+)\]", text))),
        "glibc_symbol_versions": sorted(set(re.findall(r"\bGLIBC_([0-9]+\.[0-9]+(?:\.[0-9]+)?)\b", text)),
                                        key=lambda v: tuple(map(int, v.split(".")))),
    }


production_packages = _COMMON.production_packages


def dependency_notices(metadata):
    return _COMMON.collect_cargo_dependency_notices(metadata, prefix="licenses", with_mode=True)


def package_files(binary_dir, metadata, version):
    if not re.fullmatch(r"[A-Za-z0-9_.+-]+", version):
        raise ValueError("Invalid package version")
    files = {}
    architectures, binaries = set(), {}
    for name in BINARIES:
        path = binary_dir / name
        data = read_regular(path)
        architectures.add(elf_architecture(data))
        if not os.access(path, os.X_OK):
            raise ValueError(f"Release binary is not executable: {name}")
        files[f"bin/{name}"] = (data, 0o755)
        binaries[name] = {"sha256": sha256(data), "bytes": len(data),
                          "runtime": runtime_requirements(path)}
    if len(architectures) != 1:
        raise ValueError("Desktop and CLI architectures differ")
    architecture = architectures.pop()
    notices, dependencies = dependency_notices(metadata)
    files.update(notices)
    for name in ["LICENSE", "Cargo.lock", "scripts/install_desktop.py", *ASSETS]:
        files[name] = (read_regular(ROOT / name, 4 * 1024 * 1024),
                       0o755 if name.endswith(".py") else 0o644)
    instructions = f"""GameSetupAdvisor {version} · Linux {architecture}

This archive contains the desktop app, CLI, and `gsa-run` launch wrapper, with no bundled system libraries.
It requires GTK 4.14+, libadwaita 1.5+ and compatible system libraries. See the
per-binary runtime requirements in manifest.json, including required GLIBC symbols.
A build from a newer distribution may not run on an older distribution.
Build from source on your system if these requirements are unavailable.

Install/update for your user (Python 3.11+; no root required):
  python3 scripts/install_desktop.py --binary bin/gsadvisor-desktop
The installer updates the app-menu entry, icon, metadata, and `gsa-run` wrapper. It opens no window.
Then launch GameSetupAdvisor from your application menu when convenient.

Run the CLI or launch wrapper without installing:
  ./bin/gsadvisor --help
  ./bin/gsadvisor profile --help
  ./bin/gsa-run --help

Remove this install, keeping saved launch profiles, registrations and captures:
  python3 scripts/install_desktop.py --uninstall

Assessment and settings inspection are read-only. Stop the selected game before assessment.
Launch profiles ($XDG_CONFIG_HOME/gamesetupadvisor/launch/) and opt-in Lutris/Heroic/Faugus
`gsa-run` launcher setup (with .bak backups and reversible Disable/Restore actions) write
only when explicitly requested; Steam remains manual (`gsa-run %command%`). Saving history
is explicit; nothing is uploaded. Verify the SHA-256 checksum before installing.

manifest.json records binary hashes and resolved normal/build dependency notices.
Target-conditional/build dependencies are included conservatively; system GTK,
libadwaita and other dynamically linked libraries are supplied by your distribution.
LICENSE covers this project. Individual dependency notices are under licenses/.
Source and issues: https://github.com/p1tcode/GameSetupAdvisor
"""
    files["README.txt"] = (instructions.encode(), 0o644)
    manifest = {"format": 1, "project": "GameSetupAdvisor", "version": version,
                "architecture": architecture, "binaries": binaries,
                "dependencies": dependencies,
                "files": {name: {"sha256": sha256(data), "bytes": len(data), "mode": oct(mode)}
                          for name, (data, mode) in sorted(files.items())}}
    files["manifest.json"] = ((json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode(), 0o644)
    return f"GameSetupAdvisor-{version}-linux-{architecture}", files


def archive(output, prefix, files, epoch=0):
    if epoch < 0 or epoch > 0xFFFFFFFF:
        raise ValueError("SOURCE_DATE_EPOCH must be in the gzip timestamp range")
    output.parent.mkdir(parents=True, exist_ok=True)
    if output.is_symlink() or (output.exists() and not output.is_file()):
        raise ValueError("Refusing a non-regular archive destination")
    with tempfile.NamedTemporaryFile(dir=output.parent, delete=False) as temporary:
        staged = Path(temporary.name)
    try:
        with staged.open("wb") as destination:
            with gzip.GzipFile(filename="", fileobj=destination, mode="wb", mtime=epoch) as compressed:
                with tarfile.open(fileobj=compressed, mode="w", format=tarfile.PAX_FORMAT) as bundle:
                    for name, (data, mode) in sorted(files.items()):
                        if Path(name).is_absolute() or ".." in Path(name).parts:
                            raise ValueError("Unsafe archive member")
                        member = tarfile.TarInfo(f"{prefix}/{name}")
                        member.size, member.mode, member.mtime = len(data), mode, epoch
                        member.uid = member.gid = 0
                        bundle.addfile(member, io.BytesIO(data))
        staged.chmod(0o644)
        staged.replace(output)
    finally:
        staged.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skip-build", action="store_true", help="Package already-tested release binaries")
    parser.add_argument("--binary-dir", type=Path, default=ROOT / "target/release")
    parser.add_argument("--output-dir", type=Path, default=ROOT / "target/dist")
    args = parser.parse_args()
    try:
        if not args.skip_build:
            subprocess.run(["cargo", "build", "--locked", "--release", "--workspace", "--all-features", "--bins"], cwd=ROOT, check=True)
        host = next(line.split(": ", 1)[1] for line in subprocess.check_output(["rustc", "-vV"], text=True).splitlines() if line.startswith("host: "))
        if "linux" not in host:
            raise ValueError("Release packaging currently supports Linux hosts")
        metadata = _COMMON.cargo_metadata_for_target(host)
        version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
        prefix, files = package_files(args.binary_dir, metadata, version)
        output = args.output_dir / f"{prefix}.tar.gz"
        archive(output, prefix, files, int(os.environ.get("SOURCE_DATE_EPOCH", "0")))
        checksum = sha256(output.read_bytes())
        checksum_path = output.with_name(output.name + ".sha256")
        if checksum_path.is_symlink() or (checksum_path.exists() and not checksum_path.is_file()):
            raise ValueError("Refusing a non-regular checksum destination")
        checksum_path.write_text(f"{checksum}  {output.name}\n")
        print(f"Created {output}\nSHA-256 {checksum}\nNo binaries were executed or installed.")
    except (OSError, ValueError, subprocess.CalledProcessError, StopIteration) as error:
        parser.exit(1, f"Release packaging failed: {error}\n")


if __name__ == "__main__":
    main()
