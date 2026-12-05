#!/usr/bin/env python3
"""Build and install the desktop app for the current user, or remove that install."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parent.parent
APP_ID = "io.github.p1tcode.GameSetupAdvisor"
MARKER = "X-GameSetupAdvisor-Managed=true"
ASSETS = {
    f"icons/hicolor/scalable/apps/{APP_ID}.svg": ROOT / f"data/icons/{APP_ID}.svg",
    f"metainfo/{APP_ID}.metainfo.xml": ROOT / f"data/metainfo/{APP_ID}.metainfo.xml",
}


def destinations(prefix=None):
    if prefix is not None:
        root = Path(prefix).expanduser().absolute()
        data = root / "share"
    else:
        root = Path.home() / ".local"
        data = Path(os.environ.get("XDG_DATA_HOME") or root / "share")
        if not data.is_absolute():
            raise ValueError("XDG_DATA_HOME must be an absolute path")
    return root / "bin/gsadvisor-desktop", data / f"applications/{APP_ID}.desktop"


def desktop_entry(binary):
    path = str(binary)
    # '=' is forbidden by the desktop spec; GLib cannot resolve an executable
    # containing '%' even when escaped as '%%' for the Exec field.
    if any(char in path for char in "=%") or any(ord(char) < 32 or ord(char) == 127 for char in path):
        raise ValueError("The install path cannot contain '=', '%' or control characters")
    # The Exec quoting layer is decoded after desktop-value backslash escaping.
    # https://specifications.freedesktop.org/desktop-entry/latest/exec-variables.html
    quoted = "".join("\\" + char if char in '\\"`$' else char for char in path)
    quoted = quoted.replace("\\", "\\\\")
    return (
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Name=GameSetupAdvisor\n"
        "GenericName=Game setup advisor\n"
        "Comment=Inspect Linux game settings and recommendations\n"
        f'Exec="{quoted}"\n'
        f"Icon={APP_ID}\n"
        "Terminal=false\n"
        "Categories=Game;\n"
        "Keywords=Proton;Steam;Wine;Settings;Gaming;\n"
        "StartupNotify=true\n"
        "DBusActivatable=false\n"
        f"StartupWMClass={APP_ID}\n"
        f"{MARKER}\n"
    )


def wrapper_destination(binary):
    return binary.parent / "gsa-run"


def check_owned(binary, entry, wrapper=None):
    paths = (binary, entry) if wrapper is None else (binary, entry, wrapper)
    for path in paths:
        if path.is_symlink() or (path.exists() and not path.is_file()):
            raise ValueError(f"Refusing to replace or remove a non-regular file: {path}")
    if any(path.exists() for path in paths):
        if not entry.exists() or MARKER not in entry.read_text().splitlines():
            raise ValueError(f"An existing install is not managed by this script: {entry}")


def replace_file(source, destination, mode):
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=destination.parent, delete=False) as temporary:
        temporary_path = Path(temporary.name)
    try:
        shutil.copyfile(source, temporary_path)
        temporary_path.chmod(mode)
        temporary_path.replace(destination)
    finally:
        temporary_path.unlink(missing_ok=True)


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def asset_receipt(entry):
    return entry.parent.parent / APP_ID / "install.json"


def check_assets(entry):
    """Only the closed asset list in our receipt can be replaced or removed."""
    data = entry.parent.parent
    receipt = asset_receipt(entry)
    for path in [receipt, *(data / name for name in ASSETS)]:
        if path.is_symlink() or (path.exists() and not path.is_file()):
            raise ValueError(f"Refusing a non-regular install asset: {path}")
    saved = {}
    if receipt.exists():
        if receipt.stat().st_size > 16384:
            raise ValueError("Install receipt is too large")
        document = json.loads(receipt.read_text())
        if (not isinstance(document, dict) or set(document) != {"schema", "app_id", "files"}
                or document["schema"] != 1 or document["app_id"] != APP_ID
                or not isinstance(document["files"], dict)
                or set(document["files"]) != set(ASSETS)):
            raise ValueError("Unrecognized install receipt; existing assets were preserved")
        saved = document["files"]
    for name in ASSETS:
        path = data / name
        if path.exists() and (name not in saved or saved[name] != digest(path)):
            raise ValueError(f"Install asset is unowned or modified; preserved: {path}")
    return saved


def transaction(updates, removals=()):
    """Stage backups, atomically replace each file, and restore on ordinary I/O errors."""
    with tempfile.TemporaryDirectory(prefix="gsa-install-backup-") as directory:
        previous = {}
        for index, path in enumerate([*updates, *removals]):
            if path.exists():
                backup = Path(directory) / str(index)
                shutil.copyfile(path, backup)
                previous[path] = (backup, path.stat().st_mode & 0o777)
            else:
                previous[path] = None
        changed = []
        try:
            for destination, (source, mode) in updates.items():
                replace_file(source, destination, mode)
                changed.append(destination)
            for destination in removals:
                destination.unlink(missing_ok=True)
                changed.append(destination)
        except OSError:
            for destination in reversed(changed):
                if previous[destination] is None:
                    destination.unlink(missing_ok=True)
                else:
                    source, mode = previous[destination]
                    replace_file(source, destination, mode)
            raise


def refresh_menu(entry):
    tool = shutil.which("update-desktop-database")
    if tool and entry.parent.exists():
        result = subprocess.run([tool, str(entry.parent)], check=False)
        if result.returncode:
            print("Menu cache refresh failed; the application files are in place.", file=sys.stderr)


def install(source, binary, entry, wrapper_source=None):
    source = Path(source).resolve(strict=True)
    if not source.is_file() or not os.access(source, os.X_OK):
        raise ValueError(f"Desktop binary is not an executable file: {source}")
    if wrapper_source is None:
        sibling = source.parent / "gsa-run"
        if sibling.is_file() and not sibling.is_symlink() and os.access(sibling, os.X_OK):
            wrapper_source = sibling
    else:
        wrapper_source = Path(wrapper_source).resolve(strict=True)
        if not wrapper_source.is_file() or not os.access(wrapper_source, os.X_OK):
            raise ValueError(f"Launch wrapper binary is not an executable file: {wrapper_source}")
    wrapper = wrapper_destination(binary)
    check_owned(binary, entry, wrapper)
    check_assets(entry)
    with tempfile.TemporaryDirectory(prefix="gsa-desktop-") as staging:
        staged_entry = Path(staging) / entry.name
        staged_entry.write_text(desktop_entry(binary))
        validator = shutil.which("desktop-file-validate")
        if validator:
            subprocess.run([validator, str(staged_entry)], check=True)
        files = {name: digest(path) for name, path in ASSETS.items()}
        staged_receipt = Path(staging) / "install.json"
        staged_receipt.write_text(json.dumps({"schema": 1, "app_id": APP_ID, "files": files},
                                             sort_keys=True, indent=2) + "\n")
        updates = {binary: (source, 0o755)}
        if wrapper_source is not None:
            updates[wrapper] = (wrapper_source, 0o755)
        updates.update({entry.parent.parent / name: (path, 0o644) for name, path in ASSETS.items()})
        updates[entry] = (staged_entry, 0o644)
        updates[asset_receipt(entry)] = (staged_receipt, 0o644)
        transaction(updates)
    refresh_menu(entry)
    message = f"Installed executable: {binary}\nInstalled menu entry: {entry}"
    if wrapper_source is not None:
        message += f"\nInstalled launch wrapper: {wrapper}"
    print(message)


def uninstall(binary, entry):
    wrapper = wrapper_destination(binary)
    check_owned(binary, entry, wrapper)
    owned_assets = check_assets(entry)
    transaction({}, [binary, wrapper, entry, *(entry.parent.parent / name for name in owned_assets), asset_receipt(entry)])
    refresh_menu(entry)
    print("Removed the local desktop install. Saved app data is unchanged.")


def build(debug=False):
    command = ["cargo", "build", "--locked", "--features", "desktop",
               "--bin", "gsadvisor-desktop", "--bin", "gsa-run",
               "--message-format=json-render-diagnostics"]
    if not debug:
        command.append("--release")
    result = subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True)
    for line in result.stdout.splitlines():
        artifact = json.loads(line)
        if (artifact.get("reason") == "compiler-artifact"
                and artifact.get("target", {}).get("name") == "gsadvisor-desktop"
                and artifact.get("executable")):
            return Path(artifact["executable"])
    raise ValueError("Cargo did not report a desktop executable")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prefix", type=Path, help="Install into PREFIX/bin and PREFIX/share/applications")
    parser.add_argument("--wrapper-binary", type=Path, help="Optional path to gsa-run wrapper executable")
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--debug", action="store_true", help="Build a faster development binary")
    action.add_argument("--binary", type=Path, help="Install an existing executable without building")
    action.add_argument("--uninstall", action="store_true", help="Remove only this script's installed files")
    args = parser.parse_args()
    try:
        binary, entry = destinations(args.prefix)
        check_owned(binary, entry, wrapper_destination(binary))
        if args.uninstall:
            uninstall(binary, entry)
        else:
            desktop_entry(binary)  # Reject unusable paths before spending time building.
            install(
                args.binary if args.binary else build(args.debug),
                binary,
                entry,
                wrapper_source=args.wrapper_binary,
            )
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"Desktop installation failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
