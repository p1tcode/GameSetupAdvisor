#!/usr/bin/env python3
"""Package a portable Linux AppImage using quick-sharun from a locked release build."""

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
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
DESKTOP_TEMPLATE_PATH = ROOT / f"data/applications/{APP_ID}.desktop.in"
ICON_PATH = ROOT / f"data/icons/{APP_ID}.svg"
SYMBOLIC_ICON_PATH = ROOT / f"data/icons/{APP_ID}-symbolic.svg"
PNG_ICON_PATHS = {size: ROOT / f"data/icons/{size}x{size}/{APP_ID}.png" for size in ICON_SIZES}
METAINFO_PATH = ROOT / f"data/metainfo/{APP_ID}.metainfo.xml"
STANDARD_LIB_DIRS = (
    Path("/lib"),
    Path("/lib64"),
    Path("/usr/lib"),
    Path("/usr/lib64"),
    Path("/lib/x86_64-linux-gnu"),
    Path("/usr/lib/x86_64-linux-gnu"),
    Path("/lib/aarch64-linux-gnu"),
    Path("/usr/lib/aarch64-linux-gnu"),
)
COMMON_LGPL_NAMES = ("LGPL-2.1", "LGPL-2", "LGPL-3", "GPL-2", "GPL-3", "Apache-2.0")


def sha256_file(path):
    hasher = hashlib.sha256()
    with path.open("rb") as handle:
        while chunk := handle.read(1024 * 1024):
            hasher.update(chunk)
    return hasher.hexdigest()


read_elf_header = _COMMON.read_elf_header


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
    for asset in (
        DESKTOP_TEMPLATE_PATH,
        ICON_PATH,
        SYMBOLIC_ICON_PATH,
        *PNG_ICON_PATHS.values(),
        METAINFO_PATH,
        ROOT / "LICENSE",
    ):
        if asset.is_symlink() or not asset.is_file():
            raise ValueError(f"Required package asset is missing or non-regular: {asset}")
    return architectures.pop(), resolved


def desktop_entry():
    if DESKTOP_TEMPLATE_PATH.is_symlink() or not DESKTOP_TEMPLATE_PATH.is_file():
        raise ValueError(f"Desktop entry template is missing or non-regular: {DESKTOP_TEMPLATE_PATH}")
    template = DESKTOP_TEMPLATE_PATH.read_text(encoding="utf-8")
    if "Exec=@EXEC@" not in template:
        raise ValueError(f"Desktop entry template is missing 'Exec=@EXEC@': {DESKTOP_TEMPLATE_PATH}")
    return template.replace("Exec=@EXEC@", "Exec=gsadvisor-desktop", 1)


read_regular = _COMMON.read_regular
cargo_metadata_for_arch = _COMMON.cargo_metadata_for_arch
production_packages = _COMMON.production_packages


def cargo_dependency_notices(metadata):
    return _COMMON.collect_cargo_dependency_notices(metadata, prefix="cargo", with_mode=False)


def is_shared_library_name(filename):
    return filename.endswith(".so") or ".so." in filename


def discover_bundled_libraries(appdir):
    libraries = set()
    skip_prefixes = (
        ("bin",),
        ("share", "gamesetupadvisor"),
        ("usr", "share", "doc"),
        ("usr", "share", "icons"),
        ("usr", "share", "metainfo"),
    )
    for root_str, dirnames, filenames in os.walk(appdir, followlinks=False):
        root_path = Path(root_str)
        rel_parts = root_path.relative_to(appdir).parts
        if any(rel_parts[: len(prefix)] == prefix for prefix in skip_prefixes):
            dirnames[:] = []
            continue
        for filename in filenames:
            if is_shared_library_name(filename):
                libraries.add(filename)
    return sorted(libraries)


def resolve_host_library_paths(lib_names, lib_dirs=STANDARD_LIB_DIRS):
    resolved = {}
    ldconfig = shutil.which("ldconfig")
    if ldconfig:
        proc = subprocess.run(
            [ldconfig, "-p"],
            check=False,
            capture_output=True,
            text=True,
            env={**os.environ, "LC_ALL": "C"},
        )
        if proc.returncode == 0:
            wanted = set(lib_names)
            for line in proc.stdout.splitlines():
                if " => " not in line:
                    continue
                left, right = line.split(" => ", 1)
                soname = left.strip().split(" ", 1)[0]
                if soname in wanted and soname not in resolved:
                    candidate = Path(right.strip())
                    if candidate.exists():
                        resolved[soname] = candidate
    for lib_name in lib_names:
        if lib_name in resolved:
            continue
        for directory in lib_dirs:
            candidate = directory / lib_name
            if candidate.exists():
                resolved[lib_name] = candidate
                break
    return resolved


def _dpkg_packages_for_paths(host_paths):
    dpkg = shutil.which("dpkg")
    if not dpkg or not host_paths:
        return {}
    mapping = {}
    env = {**os.environ, "LC_ALL": "C"}

    # Build ordered candidate lists per library (original path, resolved symlink, /lib <-> /usr/lib).
    candidates_by_lib = {}
    max_rounds = 0
    for lib_name, host_path in host_paths.items():
        candidates = [str(host_path)]
        resolved_str = str(host_path.resolve())
        if resolved_str not in candidates:
            candidates.append(resolved_str)
        for item in list(candidates):
            alt = "/usr" + item if item.startswith("/lib/") else (item[4:] if item.startswith("/usr/lib/") else None)
            if alt and alt not in candidates:
                candidates.append(alt)
        candidates_by_lib[lib_name] = candidates
        max_rounds = max(max_rounds, len(candidates))

    # Query in batched passes (usually 1 subprocess total) instead of one dpkg -S per library.
    for round_idx in range(max_rounds):
        candidate_to_libs = {}
        batch = []
        for lib_name, candidates in candidates_by_lib.items():
            if lib_name in mapping or round_idx >= len(candidates):
                continue
            cand = candidates[round_idx]
            if cand not in candidate_to_libs:
                candidate_to_libs[cand] = []
                batch.append(cand)
            candidate_to_libs[cand].append(lib_name)
        if not batch:
            break
        proc = subprocess.run(
            [dpkg, "-S", *batch],
            check=False,
            capture_output=True,
            text=True,
            env=env,
        )
        for line in proc.stdout.splitlines():
            if ": " not in line or line.startswith(("diversion by ", "local diversion ")):
                continue
            pkgs_part, matched_path = line.rsplit(": ", 1)
            matched_path = matched_path.strip()
            pkg = pkgs_part.split(",", 1)[0].split(":", 1)[0].strip()
            if not re.fullmatch(r"[a-z0-9][a-z0-9+.-]+", pkg):
                continue
            for lib_name in candidate_to_libs.get(matched_path, ()):
                mapping.setdefault(lib_name, pkg)
    return mapping


def _pacman_packages_for_paths(host_paths):
    pacman = shutil.which("pacman")
    if not pacman or not host_paths:
        return {}
    mapping = {}
    env = {**os.environ, "LC_ALL": "C"}
    candidates_by_lib = {}
    for lib_name, host_path in host_paths.items():
        candidates = [str(host_path)]
        resolved_str = str(host_path.resolve())
        if resolved_str not in candidates:
            candidates.append(resolved_str)
        candidates_by_lib[lib_name] = candidates

    for round_idx in range(2):
        candidate_to_libs = {}
        batch = []
        for lib_name, candidates in candidates_by_lib.items():
            if lib_name in mapping or round_idx >= len(candidates):
                continue
            cand = candidates[round_idx]
            if cand not in candidate_to_libs:
                candidate_to_libs[cand] = []
                batch.append(cand)
            candidate_to_libs[cand].append(lib_name)
        if not batch:
            break
        proc = subprocess.run(
            [pacman, "-Qo", *batch],
            check=False,
            capture_output=True,
            text=True,
            env=env,
        )
        for line in proc.stdout.splitlines():
            if " is owned by " not in line:
                continue
            matched_path, owner = line.split(" is owned by ", 1)
            matched_path = matched_path.strip()
            pkg = owner.strip().split(" ", 1)[0]
            if not pkg:
                continue
            for lib_name in candidate_to_libs.get(matched_path, ()):
                mapping.setdefault(lib_name, pkg)
    return mapping


def _rpm_packages_for_paths(host_paths):
    rpm = shutil.which("rpm")
    if not rpm or not host_paths:
        return {}
    env = {**os.environ, "LC_ALL": "C"}
    items = list(host_paths.items())
    batch_proc = subprocess.run(
        [rpm, "-qf", "--qf", "%{NAME}\n", *(str(p) for _, p in items)],
        check=False,
        capture_output=True,
        text=True,
        env=env,
    )
    if batch_proc.returncode == 0:
        lines = [line.strip() for line in batch_proc.stdout.splitlines() if line.strip()]
        if len(lines) == len(items):
            return {lib_name: pkg for (lib_name, _), pkg in zip(items, lines)}
    mapping = {}
    for lib_name, host_path in items:
        proc = subprocess.run(
            [rpm, "-qf", "--qf", "%{NAME}\n", str(host_path)],
            check=False,
            capture_output=True,
            text=True,
            env=env,
        )
        if proc.returncode == 0 and proc.stdout.strip():
            mapping[lib_name] = proc.stdout.splitlines()[0].strip()
    return mapping


def _safe_pkg_label(name):
    cleaned = re.sub(r"[^A-Za-z0-9_.+-]+", "_", name)
    if not cleaned or cleaned in (".", ".."):
        raise ValueError(f"Unsafe package name: {name!r}")
    return cleaned


def collect_system_library_notices(
    lib_names,
    *,
    doc_root=Path("/usr/share/doc"),
    common_licenses_root=Path("/usr/share/common-licenses"),
    licenses_root=Path("/usr/share/licenses"),
    lib_dirs=STANDARD_LIB_DIRS,
):
    if not lib_names:
        return {}, []

    package_files = {}
    common_files = {}
    inventory = []
    host_paths = resolve_host_library_paths(lib_names, lib_dirs=lib_dirs)

    dpkg_map = _dpkg_packages_for_paths(host_paths)
    pacman_map = {} if dpkg_map else _pacman_packages_for_paths(host_paths)
    rpm_map = {} if (dpkg_map or pacman_map) else _rpm_packages_for_paths(host_paths)
    pkg_by_lib = dpkg_map or pacman_map or rpm_map

    referenced_common = set()
    pacman_spdx_by_pkg = {}

    if pacman_map and shutil.which("pacman"):
        pkgs = sorted(set(pacman_map.values()))
        proc = subprocess.run(
            [shutil.which("pacman"), "-Qi", *pkgs],
            check=False,
            capture_output=True,
            text=True,
            env={**os.environ, "LC_ALL": "C"},
        )
        if proc.returncode == 0:
            current_pkg = None
            for line in proc.stdout.splitlines():
                if line.startswith("Name"):
                    current_pkg = line.split(":", 1)[1].strip()
                elif line.startswith("Licenses") and current_pkg:
                    raw = line.split(":", 1)[1].strip()
                    tokens = [
                        t
                        for t in re.findall(r"[A-Za-z0-9_.+-]+", raw)
                        if t not in ("AND", "OR", "WITH", "None")
                    ]
                    pacman_spdx_by_pkg.setdefault(current_pkg, set()).update(tokens)

    spdx_root = licenses_root / "spdx"

    for lib_name in lib_names:
        pkg = pkg_by_lib.get(lib_name)
        pkg_notices = []
        if pkg:
            pkg_label = _safe_pkg_label(pkg)
            base_pkg = _safe_pkg_label(pkg.split(":", 1)[0])
            # Debian/Ubuntu /usr/share/doc/<pkg>/copyright
            for candidate_pkg in (pkg_label, base_pkg):
                copyright_file = doc_root / candidate_pkg / "copyright"
                if copyright_file.is_file() and not copyright_file.is_symlink():
                    dest = f"system/{candidate_pkg}/copyright"
                    if dest not in package_files:
                        data = read_regular(copyright_file, 2 * 1024 * 1024)
                        package_files[dest] = data
                        text = data.decode("utf-8", errors="replace")
                        for match in re.findall(r"/usr/share/common-licenses/([A-Za-z0-9_.+-]+)", text):
                            referenced_common.add(match)
                    pkg_notices.append(dest)
                    break
            # Arch/Fedora /usr/share/licenses/<pkg>/*
            for candidate_pkg in (pkg_label, base_pkg):
                pkg_lic_dir = licenses_root / candidate_pkg
                if pkg_lic_dir.is_dir() and not pkg_lic_dir.is_symlink():
                    for lic_file in sorted(pkg_lic_dir.rglob("*")):
                        if lic_file.is_file() and not lic_file.is_symlink():
                            if not lic_file.resolve().is_relative_to(pkg_lic_dir.resolve()):
                                continue
                            rel = lic_file.relative_to(pkg_lic_dir).as_posix()
                            dest = f"system/{candidate_pkg}/{rel}"
                            if dest not in package_files:
                                package_files[dest] = read_regular(lic_file, 2 * 1024 * 1024)
                            pkg_notices.append(dest)
                    break
            # Arch SPDX /usr/share/licenses/spdx/<id>.txt
            if spdx_root.is_dir() and not spdx_root.is_symlink():
                for spdx_id in sorted(pacman_spdx_by_pkg.get(pkg, ())):
                    if not re.fullmatch(r"[A-Za-z0-9_.+-]+", spdx_id):
                        continue
                    candidate = spdx_root / f"{spdx_id}.txt"
                    if candidate.is_file() and not candidate.is_symlink():
                        dest = f"common/{spdx_id}.txt"
                        if dest not in package_files:
                            package_files[dest] = read_regular(candidate, 2 * 1024 * 1024)
                        pkg_notices.append(dest)
        inventory.append(
            {
                "library": lib_name,
                "package": pkg or "unresolved",
                "notices": sorted(set(pkg_notices)),
            }
        )

    # Include common LGPL/GPL license texts when present on Debian/Ubuntu or Arch SPDX stores.
    if common_licenses_root.is_dir() and not common_licenses_root.is_symlink():
        for common_name in sorted(set(COMMON_LGPL_NAMES) | referenced_common):
            if not re.fullmatch(r"[A-Za-z0-9_.+-]+", common_name):
                continue
            candidate = common_licenses_root / common_name
            if candidate.is_file() and not candidate.is_symlink():
                dest = f"common/{common_name}"
                if dest not in package_files:
                    common_files[dest] = read_regular(candidate, 2 * 1024 * 1024)

    if spdx_root.is_dir() and not spdx_root.is_symlink():
        for spdx_id in ("LGPL-2.1-only", "LGPL-2.1-or-later"):
            candidate = spdx_root / f"{spdx_id}.txt"
            if candidate.is_file() and not candidate.is_symlink():
                dest = f"common/{spdx_id}.txt"
                if dest not in package_files:
                    common_files[dest] = read_regular(candidate, 2 * 1024 * 1024)

    files = {**common_files, **package_files}
    if not files:
        raise ValueError(
            "Bundled shared libraries require system/LGPL license notices, "
            "but none could be collected on this host"
        )
    if lib_names and (not package_files or not any(item["notices"] for item in inventory)):
        raise ValueError(
            "Bundled shared libraries require per-package system/LGPL license notices, "
            "but none of the bundled libraries resolved to a package notice"
        )
    return files, inventory


def format_third_party_notices(version, architecture, cargo_inventory, system_inventory, common_files):
    lines = [
        f"GameSetupAdvisor {version} ({architecture}) - Third-Party Notices & Licenses",
        "=" * 72,
        "",
        "GameSetupAdvisor itself is licensed under the MIT License (see LICENSE).",
        "",
        "Bundled System Shared Libraries (LGPL-2.1-or-later & Related Licenses)",
        "-" * 72,
        "This AppImage bundles dynamically linked native libraries such as GTK 4,",
        "libadwaita, GLib, Pango, Cairo, and supporting system libraries.",
        "GTK, libadwaita, GLib, and several supporting libraries are licensed under",
        "the GNU Lesser General Public License (LGPL-2.1-or-later) or compatible",
        "open-source licenses. Full license texts and package copyright notices are",
        "included under usr/share/doc/gamesetupadvisor/LICENSES/.",
        "",
        "In accordance with the LGPL, you may extract, inspect, modify, or replace",
        "the bundled shared libraries and run the application with your modified or",
        "replacement libraries (for example using `--appimage-extract` and running",
        "`AppRun`, setting `LD_LIBRARY_PATH`, or `APPIMAGE_EXTRACT_AND_RUN=1`),",
        "including reverse-engineering for debugging such modifications.",
        "",
    ]
    if system_inventory:
        lines.append("Bundled shared libraries detected in AppDir:")
        for item in system_inventory:
            notices = ", ".join(item["notices"]) if item["notices"] else "see LICENSES/common/"
            lines.append(f"  - {item['library']} (package: {item['package']}; notices: {notices})")
        lines.append("")
    if common_files:
        lines.append("Included common license texts:")
        for rel in sorted(common_files):
            lines.append(f"  - LICENSES/{rel}")
        lines.append("")
    lines.extend([
        "Rust / Cargo Production Dependencies",
        "-" * 72,
    ])
    for dep in cargo_inventory:
        notices = ", ".join(f"LICENSES/{n}" for n in dep["notices"])
        lines.append(f"  - {dep['name']} {dep['version']} ({dep['license']}): {notices}")
    lines.append("")
    return "\n".join(lines)


def write_appdir_notices(
    appdir,
    version,
    architecture,
    metadata,
    *,
    doc_root=Path("/usr/share/doc"),
    common_licenses_root=Path("/usr/share/common-licenses"),
    licenses_root=Path("/usr/share/licenses"),
    lib_dirs=STANDARD_LIB_DIRS,
):
    doc_dir = appdir / "usr/share/doc/gamesetupadvisor"
    licenses_dir = doc_dir / "LICENSES"
    doc_dir.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(ROOT / "LICENSE", appdir / "LICENSE")
    shutil.copyfile(ROOT / "LICENSE", doc_dir / "LICENSE")

    cargo_files, cargo_inventory = cargo_dependency_notices(metadata)
    bundled_libs = discover_bundled_libraries(appdir)
    system_files, system_inventory = collect_system_library_notices(
        bundled_libs,
        doc_root=doc_root,
        common_licenses_root=common_licenses_root,
        licenses_root=licenses_root,
        lib_dirs=lib_dirs,
    )

    all_notice_files = {**cargo_files, **system_files}
    for rel_path, content in all_notice_files.items():
        dest = licenses_dir / rel_path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(content)
        dest.chmod(0o644)

    common_only = [rel for rel in system_files if rel.startswith("common/")]
    notices_text = format_third_party_notices(
        version,
        architecture,
        cargo_inventory,
        system_inventory,
        common_only,
    )
    notices_path = doc_dir / "THIRD-PARTY-NOTICES.txt"
    notices_path.write_text(notices_text, encoding="utf-8")
    notices_path.chmod(0o644)
    return bundled_libs, all_notice_files


def build_appimage(
    binary_dir,
    output_dir,
    quick_sharun,
    version,
    metadata=None,
    *,
    doc_root=Path("/usr/share/doc"),
    common_licenses_root=Path("/usr/share/common-licenses"),
    licenses_root=Path("/usr/share/licenses"),
    lib_dirs=STANDARD_LIB_DIRS,
):
    architecture, binaries = validate_inputs(binary_dir, version)
    sharun_path = Path(quick_sharun).resolve(strict=True)
    if not sharun_path.is_file() or not os.access(sharun_path, os.X_OK):
        raise ValueError(f"quick-sharun helper is not an executable file: {sharun_path}")
    if metadata is None:
        metadata = cargo_metadata_for_arch(architecture)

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
            "USE_HOST_DRIVERS": "0",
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
        # ~/.local/bin/gsa-run, AppStream metadata, and project + third-party/LGPL notices.
        appdir = staging / "AppDir"
        if not appdir.is_dir():
            raise ValueError("quick-sharun did not produce an AppDir directory")
        bundled_gsa_run = appdir / "share/gamesetupadvisor/gsa-run"
        bundled_gsa_run.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(binaries["gsa-run"], bundled_gsa_run)
        bundled_gsa_run.chmod(0o755)

        # Remove cross-libc-dlopen preload when USE_HOST_DRIVERS=0 so quick-sharun
        # never bridges newer host Mesa/Wayland libraries into bundled Ubuntu ld.so.
        cross_libc = appdir / "lib/sharun-preload/cross-libc-dlopen.so"
        if cross_libc.exists() or cross_libc.is_symlink():
            cross_libc.unlink()
        appdir_env = appdir / ".env"
        if appdir_env.is_file():
            kept_env_lines = [
                line
                for line in appdir_env.read_text(encoding="utf-8").splitlines()
                if not line.startswith("CROSS_LIBC_DLOPEN_")
            ]
            appdir_env.write_text(
                ("\n".join(kept_env_lines) + "\n") if kept_env_lines else "",
                encoding="utf-8",
            )

        renderer_hook = appdir / "bin/10-gsa-renderer.hook"
        renderer_hook.parent.mkdir(parents=True, exist_ok=True)
        renderer_hook.write_text(
            "# Default to GTK4's Cairo renderer and disable GDK GL/Vulkan probing\n"
            "# inside the portable AppImage so newer host Mesa/NVIDIA/Wayland drivers\n"
            "# never collide with bundled GTK/glibc.\n"
            "# GTK 4.14 reads GDK_DEBUG=gl-disable,vulkan-disable; GTK 4.16+ reads\n"
            "# GDK_DISABLE=gl,vulkan. Users can override GSK_RENDERER explicitly.\n"
            'if [ -z "${GSK_RENDERER:-}" ]; then\n'
            "        export GSK_RENDERER=cairo\n"
            "fi\n"
            'if [ "${GSK_RENDERER:-}" = "cairo" ]; then\n'
            '        if [ -z "${GDK_DEBUG:-}" ]; then\n'
            "                export GDK_DEBUG=gl-disable,vulkan-disable\n"
            "        fi\n"
            '        if [ -z "${GDK_DISABLE:-}" ]; then\n'
            "                export GDK_DISABLE=gl,vulkan\n"
            "        fi\n"
            "fi\n",
            encoding="utf-8",
        )
        renderer_hook.chmod(0o644)

        metainfo_dest = appdir / f"usr/share/metainfo/{APP_ID}.metainfo.xml"
        metainfo_dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(METAINFO_PATH, metainfo_dest)
        icon_destinations = {
            appdir / f"usr/share/icons/hicolor/scalable/apps/{APP_ID}.svg": ICON_PATH,
            appdir / f"usr/share/icons/hicolor/symbolic/apps/{APP_ID}-symbolic.svg": SYMBOLIC_ICON_PATH,
            **{
                appdir / f"usr/share/icons/hicolor/{size}x{size}/apps/{APP_ID}.png": path
                for size, path in PNG_ICON_PATHS.items()
            },
        }
        for dest, src in icon_destinations.items():
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, dest)
            dest.chmod(0o644)
        write_appdir_notices(
            appdir,
            version,
            architecture,
            metadata,
            doc_root=doc_root,
            common_licenses_root=common_licenses_root,
            licenses_root=licenses_root,
            lib_dirs=lib_dirs,
        )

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
                ["cargo", "build", "--locked", "--release", "--workspace", "--all-features", "--bins"],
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
