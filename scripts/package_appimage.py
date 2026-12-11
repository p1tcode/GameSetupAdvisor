#!/usr/bin/env python3
"""Package a portable Linux AppImage using quick-sharun from a locked release build."""

import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tempfile
import tomllib


ROOT = Path(__file__).resolve().parent.parent
APP_ID = "io.github.p1tcode.GameSetupAdvisor"
BINARIES = ("gsadvisor-desktop", "gsadvisor", "gsa-run")
ICON_PATH = ROOT / f"data/icons/{APP_ID}.svg"
METAINFO_PATH = ROOT / f"data/metainfo/{APP_ID}.metainfo.xml"


def sha256_file(path):
    hasher = hashlib.sha256()
    with path.open("rb") as handle:
        while chunk := handle.read(1024 * 1024):
            hasher.update(chunk)
    return hasher.hexdigest()


def read_elf_header(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"Release binary is not a regular file: {path.name}")
    if not os.access(path, os.X_OK):
        raise ValueError(f"Release binary is not executable: {path.name}")
    with path.open("rb") as handle:
        header = handle.read(64)
    if len(header) < 64 or header[:6] != b"\x7fELF\x02\x01":
        raise ValueError(f"Release binary must be a 64-bit little-endian Linux ELF: {path.name}")
    machine = struct.unpack_from("<H", header, 18)[0]
    if machine not in (62, 183):
        raise ValueError(f"Unsupported ELF architecture ({machine}) in {path.name}")
    return {62: "x86_64", 183: "aarch64"}[machine]


def validate_inputs(binary_dir, version):
    if not re.fullmatch(r"[A-Za-z0-9_.+-]+", version):
        raise ValueError(f"Invalid package version: {version!r}")
    architectures = set()
    resolved = {}
    for name in BINARIES:
        path = binary_dir / name
        architectures.add(read_elf_header(path))
        resolved[name] = path.resolve()
    if len(architectures) != 1:
        raise ValueError("Release binaries have mismatched CPU architectures")
    for asset in (ICON_PATH, METAINFO_PATH, ROOT / "LICENSE"):
        if asset.is_symlink() or not asset.is_file():
            raise ValueError(f"Required package asset is missing or non-regular: {asset}")
    return architectures.pop(), resolved


def desktop_entry():
    return (
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Name=GameSetupAdvisor\n"
        "GenericName=Game setup advisor\n"
        "Comment=Inspect Linux game settings, manage tweaks and Gamescope profiles\n"
        "Exec=gsadvisor-desktop\n"
        f"Icon={APP_ID}\n"
        "Terminal=false\n"
        "Categories=Game;\n"
        "Keywords=Proton;Steam;Wine;Gamescope;Settings;Gaming;\n"
        "StartupNotify=true\n"
        "DBusActivatable=false\n"
        f"StartupWMClass={APP_ID}\n"
    )


def build_appimage(binary_dir, output_dir, quick_sharun, version):
    architecture, binaries = validate_inputs(binary_dir, version)
    sharun_path = Path(quick_sharun).resolve(strict=True)
    if not sharun_path.is_file() or not os.access(sharun_path, os.X_OK):
        raise ValueError(f"quick-sharun helper is not an executable file: {sharun_path}")

    output_dir = output_dir.resolve()
    output_dir.mkdir(parents=True, exist_ok=True)
    out_name = f"GameSetupAdvisor-{version}-linux-{architecture}.AppImage"
    out_path = output_dir / out_name
    checksum_path = output_dir / f"{out_name}.sha256"
    for dest in (out_path, checksum_path):
        if dest.is_symlink() or (dest.exists() and not dest.is_file()):
            raise ValueError(f"Refusing non-regular output destination: {dest}")

    with tempfile.TemporaryDirectory(prefix="gsa-appimage-") as staging_str:
        staging = Path(staging_str)
        desktop_file = staging / f"{APP_ID}.desktop"
        desktop_file.write_text(desktop_entry(), encoding="utf-8")
        validator = shutil.which("desktop-file-validate")
        if validator:
            subprocess.run([validator, str(desktop_file)], check=True)

        staged_out = staging / "out"
        staged_out.mkdir()
        env = {
            **os.environ,
            "ARCH": architecture,
            "VERSION": version,
            "DESKTOP": str(desktop_file),
            "ICON": str(ICON_PATH),
            "MAIN_BIN": "gsadvisor-desktop",
            "DEPLOY_GTK": "1",
            "GTK_DIR": "gtk-4.0",
            "USE_HOST_DRIVERS": "1",
            "DEPLOY_OPENGL": "0",
            "DEPLOY_VULKAN": "0",
            "OUTPATH": str(staged_out),
            "OUTNAME": out_name,
        }

        # Step 1: Bundle GUI + CLI with GTK4/libadwaita/SVG runtime via quick-sharun.
        subprocess.run(
            [str(sharun_path), str(binaries["gsadvisor-desktop"]), str(binaries["gsadvisor"])],
            cwd=staging,
            env=env,
            check=True,
        )

        # Step 2: Embed the untouched standalone native gsa-run binary for persistent sync to
        # ~/.local/bin/gsa-run, plus AppStream metadata and project license.
        appdir = staging / "AppDir"
        if not appdir.is_dir():
            raise ValueError("quick-sharun did not produce an AppDir directory")
        bundled_gsa_run = appdir / "share/gamesetupadvisor/gsa-run"
        bundled_gsa_run.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(binaries["gsa-run"], bundled_gsa_run)
        bundled_gsa_run.chmod(0o755)

        metainfo_dest = appdir / f"usr/share/metainfo/{APP_ID}.metainfo.xml"
        metainfo_dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(METAINFO_PATH, metainfo_dest)
        shutil.copyfile(ROOT / "LICENSE", appdir / "LICENSE")

        # Step 3: Pack AppDir into the final portable AppImage.
        subprocess.run(
            [str(sharun_path), "--make-appimage"],
            cwd=staging,
            env=env,
            check=True,
        )

        produced = sorted(
            p for p in staged_out.glob("*.AppImage") if p.is_file() and not p.is_symlink()
        )
        if len(produced) != 1:
            raise ValueError(f"Expected exactly one AppImage in staging output, found {len(produced)}")
        shutil.copyfile(produced[0], out_path)

    if out_path.is_symlink() or not out_path.is_file():
        raise ValueError(f"Expected AppImage artifact was not produced: {out_path}")
    out_path.chmod(0o755)
    digest = sha256_file(out_path)
    checksum_path.write_text(f"{digest}  {out_name}\n", encoding="utf-8")
    return out_path, checksum_path, digest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skip-build", action="store_true", help="Reuse already-built release binaries")
    parser.add_argument("--binary-dir", type=Path, default=ROOT / "target/release")
    parser.add_argument("--output-dir", type=Path, default=ROOT / "target/dist")
    parser.add_argument(
        "--quick-sharun",
        type=Path,
        required=True,
        help="Path to the executable quick-sharun helper script",
    )
    args = parser.parse_args()
    try:
        if not args.skip_build:
            subprocess.run(
                ["cargo", "build", "--locked", "--release", "--all-features", "--bins"],
                cwd=ROOT,
                check=True,
            )
        version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
        out_path, _, digest = build_appimage(
            args.binary_dir,
            args.output_dir,
            args.quick_sharun,
            version,
        )
        print(f"Created {out_path}\nSHA-256 {digest}")
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"AppImage packaging failed: {error}\n")


if __name__ == "__main__":
    main()
