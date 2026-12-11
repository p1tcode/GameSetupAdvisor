#!/usr/bin/env python3
"""Create a deterministic Linux desktop/CLI archive from a locked release build."""

import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tarfile
import tempfile
import tomllib


ROOT = Path(__file__).resolve().parent.parent
APP_ID = "io.github.p1tcode.GameSetupAdvisor"
BINARIES = ("gsadvisor", "gsadvisor-desktop", "gsa-run")
ICON_SIZES = (64, 128, 256, 512)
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
    if path.is_symlink() or not path.is_file() or path.stat().st_size > maximum:
        raise ValueError(f"Not a regular bounded package input: {path.name}")
    return path.read_bytes()


def elf_architecture(data):
    if len(data) < 64 or data[:6] != b"\x7fELF\x02\x01":
        raise ValueError("Release binaries must be 64-bit little-endian Linux ELF files")
    machine = struct.unpack_from("<H", data, 18)[0]
    if machine not in (62, 183):
        raise ValueError("Unsupported release architecture")
    return {62: "x86_64", 183: "aarch64"}[machine]


def runtime_requirements(binary):
    text = subprocess.check_output(["readelf", "--dynamic", "--version-info", str(binary)],
                                   text=True, env={**os.environ, "LC_ALL": "C"})
    return {
        "shared_libraries": sorted(set(re.findall(r"Shared library: \[([^\]\n]+)\]", text))),
        "glibc_symbol_versions": sorted(set(re.findall(r"\bGLIBC_([0-9]+\.[0-9]+(?:\.[0-9]+)?)\b", text)),
                                        key=lambda v: tuple(map(int, v.split(".")))),
    }


def production_packages(metadata):
    """Include normal/build dependencies; never mistake dev-only crates for the app."""
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    workspace_members = set(metadata.get("workspace_members") or ())
    if workspace_members:
        pending = list(workspace_members)
        excluded = workspace_members
    else:
        root = metadata["resolve"]["root"]
        pending = [root]
        excluded = {root}
    selected = set()
    while pending:
        package = pending.pop()
        if package in selected:
            continue
        selected.add(package)
        pending.extend(dep["pkg"] for dep in nodes[package]["deps"]
                       if any(kind["kind"] != "dev" for kind in dep["dep_kinds"]))
    return sorted((p for p in metadata["packages"] if p["id"] in selected and p["id"] not in excluded),
                  key=lambda p: (p["name"], p["version"]))


def dependency_notices(metadata):
    files, inventory = {}, []
    for package in production_packages(metadata):
        root = Path(package["manifest_path"]).parent.resolve()
        label = f"{package['name']}-{package['version']}"
        if not re.fullmatch(r"[A-Za-z0-9_.+-]+", label):
            raise ValueError("Unexpected dependency name/version")
        candidates = [p for p in root.iterdir() if p.is_file()
                      and p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT"))]
        if package.get("license_file"):
            candidates.append(root / package["license_file"])
        for directory in (root / "LICENSES", root / "licenses"):
            if directory.is_dir() and not directory.is_symlink():
                candidates.extend(p for p in directory.iterdir() if p.is_file())
        candidates = sorted(set(candidates))
        if not candidates or len(candidates) > 64 or not package.get("license"):
            raise ValueError(f"Dependency notice review required: {label}")
        notice_names = []
        for path in candidates:
            if not path.resolve().is_relative_to(root):
                raise ValueError(f"Dependency license escapes its package: {label}")
            relative = path.relative_to(root).as_posix()
            destination = f"licenses/{label}/{relative}"
            files[destination] = (read_regular(path, 1024 * 1024), 0o644)
            notice_names.append(destination)
        if package["name"] == "libsqlite3-sys":
            # Retain SQLite's public-domain notice, without bundling implementation.
            with (root / "sqlite3/sqlite3.c").open("r", encoding="utf-8") as source:
                header = source.read(8192)
            notice = re.search(r"/\*\n\*\* 2001 September 15.*?\*/", header, re.S)
            if notice is None or "disclaims copyright" not in notice.group():
                raise ValueError("Bundled SQLite notice needs review")
            destination = f"licenses/{label}/SQLite-NOTICE.txt"
            files[destination] = ((notice.group() + "\nhttps://sqlite.org/copyright.html\n").encode(), 0o644)
            notice_names.append(destination)
        inventory.append({"name": package["name"], "version": package["version"],
                          "license": package["license"], "notices": notice_names})
    return files, inventory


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
        metadata = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--all-features", "--filter-platform", host, "--format-version", "1"], cwd=ROOT))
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
