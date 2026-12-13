#!/usr/bin/env python3
"""Shared packaging helpers: ELF validation, Cargo metadata, and Rust dependency notices."""

import argparse
import json
import os
from pathlib import Path
import re
import struct
import subprocess


ROOT = Path(__file__).resolve().parent.parent
APP_ID = "io.github.p1tcode.GameSetupAdvisor"
BINARIES = ("gsadvisor", "gsadvisor-desktop", "gsa-run")
ICON_SIZES = (64, 128, 256, 512)


def read_regular(path, maximum=4 * 1024 * 1024, *, context="license/notice input", name_only=False):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > maximum:
        label = path.name if name_only else str(path)
        raise ValueError(f"Not a regular bounded {context}: {label}")
    return path.read_bytes()


def elf_architecture(data, *, name=None):
    if len(data) < 64 or data[:6] != b"\x7fELF\x02\x01":
        if name:
            raise ValueError(f"Release binary must be a 64-bit little-endian Linux ELF: {name}")
        raise ValueError("Release binaries must be 64-bit little-endian Linux ELF files")
    machine = struct.unpack_from("<H", data, 18)[0]
    if machine not in (62, 183):
        if name:
            raise ValueError(f"Unsupported ELF architecture ({machine}) in {name}")
        raise ValueError("Unsupported release architecture")
    return {62: "x86_64", 183: "aarch64"}[machine]


def read_elf_header(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"Release binary is not a regular file: {path.name}")
    if not os.access(path, os.X_OK):
        raise ValueError(f"Release binary is not executable: {path.name}")
    with path.open("rb") as handle:
        header = handle.read(64)
    return elf_architecture(header, name=path.name)


def cargo_metadata_for_target(target):
    output = subprocess.check_output(
        [
            "cargo",
            "metadata",
            "--locked",
            "--all-features",
            "--filter-platform",
            target,
            "--format-version",
            "1",
        ],
        cwd=ROOT,
        text=True,
    )
    return json.loads(output)


def cargo_metadata_for_arch(architecture):
    target = {
        "x86_64": "x86_64-unknown-linux-gnu",
        "amd64": "x86_64-unknown-linux-gnu",
        "aarch64": "aarch64-unknown-linux-gnu",
        "arm64": "aarch64-unknown-linux-gnu",
    }[architecture]
    return cargo_metadata_for_target(target)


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
        pending.extend(
            dep["pkg"]
            for dep in nodes[package]["deps"]
            if any(kind["kind"] != "dev" for kind in dep["dep_kinds"])
        )
    return sorted(
        (p for p in metadata["packages"] if p["id"] in selected and p["id"] not in excluded),
        key=lambda p: (p["name"], p["version"]),
    )


def collect_cargo_dependency_notices(metadata, *, prefix="licenses", with_mode=False):
    files, inventory = {}, []
    for package in production_packages(metadata):
        root = Path(package["manifest_path"]).parent.resolve()
        label = f"{package['name']}-{package['version']}"
        if not re.fullmatch(r"[A-Za-z0-9_.+-]+", label):
            raise ValueError(f"Unexpected dependency name/version: {label}")
        candidates = [
            p
            for p in root.iterdir()
            if p.is_file()
            and p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT"))
        ]
        if package.get("license_file"):
            candidates.append(root / package["license_file"])
        for directory in (root / "LICENSES", root / "licenses"):
            if directory.is_dir() and not directory.is_symlink():
                candidates.extend(p for p in directory.iterdir() if p.is_file())
        candidates = sorted(set(candidates))
        if not candidates or len(candidates) > 64 or not package.get("license"):
            raise ValueError(f"Dependency notice review required: {label}")
        notice_names = []
        prefix_part = f"{prefix}/" if prefix else ""
        for path in candidates:
            if not path.resolve().is_relative_to(root):
                raise ValueError(f"Dependency license escapes its package: {label}")
            relative = path.relative_to(root).as_posix()
            destination = f"{prefix_part}{label}/{relative}"
            content = read_regular(path, 1024 * 1024)
            files[destination] = (content, 0o644) if with_mode else content
            notice_names.append(destination)
        if package["name"] == "libsqlite3-sys":
            # Retain SQLite's public-domain notice, without bundling implementation.
            with (root / "sqlite3/sqlite3.c").open("r", encoding="utf-8") as source:
                header = source.read(8192)
            notice = re.search(r"/\*\n\*\* 2001 September 15.*?\*/", header, re.S)
            if notice is None or "disclaims copyright" not in notice.group():
                raise ValueError("Bundled SQLite notice needs review")
            destination = f"{prefix_part}{label}/SQLite-NOTICE.txt"
            content = (notice.group() + "\nhttps://sqlite.org/copyright.html\n").encode("utf-8")
            files[destination] = (content, 0o644) if with_mode else content
            notice_names.append(destination)
        inventory.append(
            {
                "name": package["name"],
                "version": package["version"],
                "license": package["license"],
                "notices": notice_names,
            }
        )
    return files, inventory


def write_cargo_notices(output_dir, *, arch=None):
    if arch:
        metadata = cargo_metadata_for_arch(arch)
    else:
        host = next(
            line.split(": ", 1)[1]
            for line in subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
            if line.startswith("host: ")
        )
        metadata = cargo_metadata_for_target(host)
    files, _inventory = collect_cargo_dependency_notices(metadata, prefix="", with_mode=False)
    output_dir = Path(output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    for rel_path, content in files.items():
        dest = output_dir / rel_path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(content)
        dest.chmod(0o644)
    return len(files)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write-licenses", type=Path, required=True, help="Directory to write crate notices into")
    parser.add_argument("--arch", help="Target architecture (x86_64, amd64, aarch64, arm64)")
    args = parser.parse_args()
    write_cargo_notices(args.write_licenses, arch=args.arch)


if __name__ == "__main__":
    main()
