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
ENV_DROPIN_NAME = "60-gamesetupadvisor-path.conf"
PLASMA_ENV_NAME = "60-gamesetupadvisor-path.sh"
ENV_MARKER = f"# {MARKER}"
ICON_SIZES = (64, 128, 256, 512)
DESKTOP_TEMPLATE_PATH = ROOT / f"data/applications/{APP_ID}.desktop.in"
ASSETS = {
    f"icons/hicolor/scalable/apps/{APP_ID}.svg": ROOT / f"data/icons/{APP_ID}.svg",
    f"icons/hicolor/symbolic/apps/{APP_ID}-symbolic.svg": ROOT / f"data/icons/{APP_ID}-symbolic.svg",
    **{
        f"icons/hicolor/{size}x{size}/apps/{APP_ID}.png": ROOT / f"data/icons/{size}x{size}/{APP_ID}.png"
        for size in ICON_SIZES
    },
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


def config_home():
    config_env = os.environ.get("XDG_CONFIG_HOME")
    if config_env:
        config = Path(config_env)
        if not config.is_absolute():
            raise ValueError("XDG_CONFIG_HOME must be an absolute path")
        return config
    return Path.home() / ".config"


def env_dropin_destination():
    return config_home() / "environment.d" / ENV_DROPIN_NAME


def plasma_env_destination(env_dropin=None):
    if env_dropin is not None:
        return env_dropin.parent.parent / "plasma-workspace" / "env" / PLASMA_ENV_NAME
    return config_home() / "plasma-workspace" / "env" / PLASMA_ENV_NAME


def validate_path_dir(bin_dir):
    text = str(bin_dir)
    if (
        not bin_dir.is_absolute()
        or text != text.strip()
        or any(ch in text for ch in ':"\'`$\\\n\r\t')
        or any(ord(ch) < 32 or ord(ch) == 127 for ch in text)
    ):
        raise ValueError(f"Refusing to export unsafe PATH directory: {bin_dir}")
    return text


def env_dropin_content(bin_dir):
    validated = validate_path_dir(bin_dir)
    home_local_bin = Path.home() / ".local/bin"
    entry = "${HOME}/.local/bin" if bin_dir == home_local_bin else validated
    return (
        f"{ENV_MARKER}\n"
        "# Adds GameSetupAdvisor's bin directory to graphical session PATH so launchers can run gsa-run directly.\n"
        f"PATH={entry}${{PATH:+:$PATH}}\n"
    )


def plasma_env_content(bin_dir):
    validated = validate_path_dir(bin_dir)
    home_local_bin = Path.home() / ".local/bin"
    entry = "$HOME/.local/bin" if bin_dir == home_local_bin else validated
    return (
        f"{ENV_MARKER}\n"
        "# Sourced by KDE Plasma after /etc/profile and before systemd import-environment.\n"
        'case ":${PATH:-}:" in\n'
        f'    *:"{entry}":*) ;;\n'
        f'    *) export PATH="{entry}${{PATH:+:$PATH}}" ;;\n'
        "esac\n"
    )


def check_owned_env_dropin(dropin):
    if dropin is None:
        return
    for path in (dropin, plasma_env_destination(dropin)):
        if path.is_symlink() or (path.exists() and not path.is_file()):
            raise ValueError(f"Refusing to replace or remove a non-regular file: {path}")
        if path.exists():
            if ENV_MARKER not in path.read_text().splitlines():
                raise ValueError(f"An existing session PATH file is not managed by this script: {path}")


def render_desktop_template(exec_value):
    if DESKTOP_TEMPLATE_PATH.is_symlink() or not DESKTOP_TEMPLATE_PATH.is_file():
        raise ValueError(f"Desktop entry template is missing or non-regular: {DESKTOP_TEMPLATE_PATH}")
    template = DESKTOP_TEMPLATE_PATH.read_text(encoding="utf-8")
    if "Exec=@EXEC@" not in template:
        raise ValueError(f"Desktop entry template is missing 'Exec=@EXEC@': {DESKTOP_TEMPLATE_PATH}")
    return template.replace("Exec=@EXEC@", f"Exec={exec_value}", 1)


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
    rendered = render_desktop_template(f'"{quoted}"').rstrip("\n")
    return f"{rendered}\n{MARKER}\n"


def wrapper_destination(binary):
    return binary.parent / "gsa-run"


def cli_destination(binary):
    return binary.parent / "gsadvisor"


def is_plasma_present(env_dropin=None):
    for var in ("XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION"):
        value = os.environ.get(var, "").lower()
        if "kde" in value or "plasma" in value:
            return True
    if os.environ.get("KDE_FULL_SESSION") or os.environ.get("KDE_SESSION_VERSION"):
        return True
    if any(shutil.which(cmd) for cmd in ("plasmashell", "startplasma-wayland", "startplasma-x11")):
        return True
    if env_dropin is not None:
        plasma_dir = plasma_env_destination(env_dropin).parent.parent
        if plasma_dir.is_dir() and not plasma_dir.is_symlink():
            return True
    return False


def is_gsa_run_binary(path, wrapper_source=None):
    if path.is_symlink() or not path.is_file():
        return False
    try:
        if path.stat().st_size > 64 * 1024 * 1024:
            return False
        data = path.read_bytes()
    except OSError:
        return False
    if wrapper_source is not None:
        try:
            if data == wrapper_source.read_bytes():
                return True
        except OSError:
            pass
    if data.startswith(b"\x7fELF") and (
        b"gsa-run" in data or b"GSA_DISABLE" in data or b"gamesetupadvisor" in data
    ):
        return True
    return MARKER.encode("utf-8") in data


def check_owned(binary, entry, wrapper=None, cli=None, *, allow_existing_wrapper=False):
    paths = [p for p in (binary, entry, wrapper, cli) if p is not None]
    for path in paths:
        if path.is_symlink() or (path.exists() and not path.is_file()):
            raise ValueError(f"Refusing to replace or remove a non-regular file: {path}")
    if entry.exists():
        if MARKER not in entry.read_text().splitlines():
            raise ValueError(f"An existing install is not managed by this script: {entry}")
        return
    unmanaged_core = [p for p in (binary, cli) if p is not None and p.exists()]
    if unmanaged_core or (not allow_existing_wrapper and wrapper is not None and wrapper.exists()):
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


def is_safe_relative_asset(name):
    if not isinstance(name, str) or not name:
        return False
    path = Path(name)
    return not path.is_absolute() and ".." not in path.parts and "." not in path.parts


RECEIPT_REQUIRED_KEYS = {"schema", "app_id", "files"}
RECEIPT_ALLOWED_KEYS = RECEIPT_REQUIRED_KEYS | {"wrapper_managed", "wrapper_backup_sha256"}


def read_receipt_document(entry):
    receipt = asset_receipt(entry)
    if not receipt.exists():
        return None
    if receipt.is_symlink() or not receipt.is_file():
        raise ValueError(f"Refusing a non-regular install asset: {receipt}")
    if receipt.stat().st_size > 16384:
        raise ValueError("Install receipt is too large")
    try:
        document = json.loads(receipt.read_text())
    except json.JSONDecodeError as error:
        raise ValueError("Unrecognized install receipt; existing assets were preserved") from error
    if (not isinstance(document, dict)
            or not RECEIPT_REQUIRED_KEYS.issubset(document)
            or not set(document).issubset(RECEIPT_ALLOWED_KEYS)
            or document["schema"] != 1 or document["app_id"] != APP_ID
            or not isinstance(document["files"], dict)
            or not all(is_safe_relative_asset(k) and isinstance(v, str) for k, v in document["files"].items())
            or not set(document["files"]).issubset(ASSETS)):
        raise ValueError("Unrecognized install receipt; existing assets were preserved")
    if "wrapper_managed" in document and not isinstance(document["wrapper_managed"], bool):
        raise ValueError("Unrecognized install receipt; existing assets were preserved")
    if ("wrapper_backup_sha256" in document
            and document["wrapper_backup_sha256"] is not None
            and not isinstance(document["wrapper_backup_sha256"], str)):
        raise ValueError("Unrecognized install receipt; existing assets were preserved")
    return document


def check_assets(entry):
    """Only known assets recorded in our receipt can be replaced or removed."""
    data = entry.parent.parent
    receipt = asset_receipt(entry)
    for path in [receipt, *(data / name for name in ASSETS)]:
        if path.is_symlink() or (path.exists() and not path.is_file()):
            raise ValueError(f"Refusing a non-regular install asset: {path}")
    document = read_receipt_document(entry)
    saved = document["files"] if document is not None else {}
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


def refresh_icon_cache(entry):
    icon_theme_dir = entry.parent.parent / "icons/hicolor"
    tool = shutil.which("gtk-update-icon-cache") or shutil.which("gtk4-update-icon-cache")
    if tool and icon_theme_dir.is_dir() and not icon_theme_dir.is_symlink():
        try:
            result = subprocess.run([tool, "-f", "-t", "-q", str(icon_theme_dir)], check=False)
        except OSError:
            print("Icon cache refresh failed; the application files are in place.", file=sys.stderr)
            return
        if result.returncode:
            print("Icon cache refresh failed; the application files are in place.", file=sys.stderr)


def refresh_menu(entry):
    tool = shutil.which("update-desktop-database")
    if tool and entry.parent.exists():
        result = subprocess.run([tool, str(entry.parent)], check=False)
        if result.returncode:
            print("Menu cache refresh failed; the application files are in place.", file=sys.stderr)
    refresh_icon_cache(entry)


def prune_empty_parents(paths, stop_dirs):
    stops = {p.resolve() if p.exists() else p for p in stop_dirs}
    candidates = []
    for path in paths:
        current = path.parent
        while current != current.parent:
            resolved = current.resolve() if current.exists() else current
            if resolved in stops or current in stop_dirs:
                break
            candidates.append(current)
            current = current.parent
    for directory in sorted(set(candidates), key=lambda p: len(p.parts), reverse=True):
        if directory.is_symlink() or not directory.is_dir():
            continue
        try:
            directory.rmdir()
        except OSError:
            pass


def refresh_session_path(bin_dir):
    """Update live systemd --user / D-Bus activation PATH (KDE Plasma, GNOME) without re-login."""
    dir_str = validate_path_dir(bin_dir)
    systemctl = shutil.which("systemctl")
    dbus_update = shutil.which("dbus-update-activation-environment")
    if not systemctl and not dbus_update:
        return "persisted_only"

    current_path = None
    if systemctl:
        try:
            probe = subprocess.run(
                [systemctl, "--user", "show-environment"],
                check=False,
                capture_output=True,
                text=True,
                timeout=5,
            )
        except (OSError, subprocess.SubprocessError):
            probe = None
        if probe is not None and probe.returncode == 0:
            for line in probe.stdout.splitlines():
                if line.startswith("PATH="):
                    current_path = line[5:]
                    break
        else:
            systemctl = None  # No reachable user systemd manager in this environment

    if current_path is None:
        current_path = os.environ.get("PATH", "")

    entries = [p for p in current_path.split(":") if p]
    if dir_str in entries:
        return "already_set"

    new_path = ":".join([dir_str, *entries])
    updated = False
    if systemctl:
        try:
            res = subprocess.run(
                [systemctl, "--user", "set-environment", f"PATH={new_path}"],
                check=False,
                capture_output=True,
                text=True,
                timeout=5,
            )
            if res.returncode == 0:
                updated = True
        except (OSError, subprocess.SubprocessError):
            pass
    if dbus_update:
        env = {**os.environ, "PATH": new_path}
        cmd = [dbus_update, "--systemd", "PATH"] if systemctl else [dbus_update, "PATH"]
        try:
            res = subprocess.run(
                cmd,
                env=env,
                check=False,
                capture_output=True,
                text=True,
                timeout=5,
            )
            if res.returncode == 0:
                updated = True
        except (OSError, subprocess.SubprocessError):
            pass

    return "updated" if updated else "persisted_only"


def install(
    source,
    binary,
    entry,
    wrapper_source=None,
    env_dropin=None,
    update_live_session=False,
    cli_source=None,
):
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
    if cli_source is None:
        sibling_cli = source.parent / "gsadvisor"
        if sibling_cli.is_file() and not sibling_cli.is_symlink() and os.access(sibling_cli, os.X_OK):
            cli_source = sibling_cli
    else:
        cli_source = Path(cli_source).resolve(strict=True)
        if not cli_source.is_file() or not os.access(cli_source, os.X_OK):
            raise ValueError(f"CLI binary is not an executable file: {cli_source}")
    wrapper = wrapper_destination(binary)
    cli = cli_destination(binary)
    check_owned(binary, entry, wrapper, cli, allow_existing_wrapper=True)
    check_owned_env_dropin(env_dropin)
    check_assets(entry)
    prev_receipt = read_receipt_document(entry) or {}
    install_plasma_env = env_dropin is not None and is_plasma_present(env_dropin)
    wrapper_backup = None
    wrapper_backup_sha256 = prev_receipt.get("wrapper_backup_sha256")
    wrapper_managed = bool(prev_receipt.get("wrapper_managed", False))
    with tempfile.TemporaryDirectory(prefix="gsa-desktop-") as staging:
        staged_entry = Path(staging) / entry.name
        staged_entry.write_text(desktop_entry(binary))
        validator = shutil.which("desktop-file-validate")
        if validator:
            subprocess.run([validator, str(staged_entry)], check=True)
        files = {name: digest(path) for name, path in ASSETS.items()}
        updates = {binary: (source, 0o755)}
        if cli_source is not None:
            updates[cli] = (cli_source, 0o755)
        if wrapper_source is not None:
            previously_managed = bool(prev_receipt.get("wrapper_managed", False))
            wrapper_managed = True
            if wrapper.exists() and not previously_managed and not is_gsa_run_binary(wrapper, wrapper_source):
                wrapper_backup = wrapper.with_name(f"{wrapper.name}.bak")
                if wrapper_backup.is_symlink() or (wrapper_backup.exists() and not wrapper_backup.is_file()):
                    raise ValueError(f"Refusing to overwrite non-regular backup file: {wrapper_backup}")
                staged_backup = Path(staging) / f"{wrapper.name}.bak"
                shutil.copyfile(wrapper, staged_backup)
                wrapper_backup_sha256 = digest(staged_backup)
                updates[wrapper_backup] = (staged_backup, wrapper.stat().st_mode & 0o777)
            updates[wrapper] = (wrapper_source, 0o755)
        receipt_doc = {
            "schema": 1,
            "app_id": APP_ID,
            "files": files,
            "wrapper_managed": wrapper_managed,
        }
        if wrapper_backup_sha256 is not None:
            receipt_doc["wrapper_backup_sha256"] = wrapper_backup_sha256
        staged_receipt = Path(staging) / "install.json"
        staged_receipt.write_text(json.dumps(receipt_doc, sort_keys=True, indent=2) + "\n")
        updates.update({entry.parent.parent / name: (path, 0o644) for name, path in ASSETS.items()})
        updates[entry] = (staged_entry, 0o644)
        updates[asset_receipt(entry)] = (staged_receipt, 0o644)
        if env_dropin is not None:
            staged_dropin = Path(staging) / ENV_DROPIN_NAME
            staged_dropin.write_text(env_dropin_content(binary.parent))
            updates[env_dropin] = (staged_dropin, 0o644)
            if install_plasma_env:
                plasma_env = plasma_env_destination(env_dropin)
                staged_plasma = Path(staging) / PLASMA_ENV_NAME
                staged_plasma.write_text(plasma_env_content(binary.parent))
                updates[plasma_env] = (staged_plasma, 0o755)
        transaction(updates)
    refresh_menu(entry)
    path_status = None
    if env_dropin is not None and update_live_session:
        path_status = refresh_session_path(binary.parent)
    message = f"Installed executable: {binary}\nInstalled menu entry: {entry}"
    if cli_source is not None:
        message += f"\nInstalled CLI executable: {cli}"
    if wrapper_source is not None:
        message += f"\nInstalled launch wrapper: {wrapper}"
    if wrapper_backup is not None:
        message += f"\nBacked up existing gsa-run to: {wrapper_backup}"
    if env_dropin is not None:
        plasma_env = plasma_env_destination(env_dropin)
        configured = f"{env_dropin} and {plasma_env}" if install_plasma_env else str(env_dropin)
        config_label = "configs" if install_plasma_env else "config"
        if path_status == "updated":
            message += f"\nInstalled session PATH {config_label}: {configured}"
            if install_plasma_env:
                message += (
                    "\nUpdated systemd --user / D-Bus PATH. Note: on KDE Plasma, log out and back in once "
                    "so the plasma-workspace env script loads into Steam and desktop launchers; until then GSA automatically uses the full path to gsa-run."
                )
        elif path_status == "already_set":
            message += f"\nInstalled session PATH {config_label}: {configured} (already in live session PATH)"
        else:
            message += f"\nInstalled session PATH {config_label}: {configured} (takes effect on next graphical login)"
    print(message)


def uninstall(binary, entry, env_dropin=None):
    wrapper = wrapper_destination(binary)
    cli = cli_destination(binary)
    check_owned(binary, entry, wrapper, cli)
    check_owned_env_dropin(env_dropin)
    receipt_doc = read_receipt_document(entry) or {}
    owned_assets = check_assets(entry)
    wrapper_managed = receipt_doc.get("wrapper_managed")
    # Never delete a gsa-run binary this script did not install. For legacy receipts
    # without `wrapper_managed`, only remove if it looks like a gsa-run binary.
    remove_wrapper = (
        wrapper_managed is True
        or (wrapper_managed is None and is_gsa_run_binary(wrapper))
    )
    wrapper_backup = wrapper.with_name(f"{wrapper.name}.bak")
    backup_sha = receipt_doc.get("wrapper_backup_sha256")
    restore_backup = (
        remove_wrapper
        and isinstance(backup_sha, str)
        and not wrapper_backup.is_symlink()
        and wrapper_backup.is_file()
        and digest(wrapper_backup) == backup_sha
    )
    removals = [
        binary,
        cli,
        entry,
        *(entry.parent.parent / name for name in owned_assets),
        asset_receipt(entry),
    ]
    if restore_backup:
        removals.append(wrapper_backup)
    elif remove_wrapper:
        removals.append(wrapper)
    stop_dirs = {binary.parent.parent, entry.parent.parent}
    if env_dropin is not None:
        removals.extend([env_dropin, plasma_env_destination(env_dropin)])
        stop_dirs.add(env_dropin.parent.parent)
    with tempfile.TemporaryDirectory(prefix="gsa-desktop-uninstall-") as staging:
        updates = {}
        if restore_backup:
            staged_restore = Path(staging) / wrapper.name
            shutil.copyfile(wrapper_backup, staged_restore)
            updates[wrapper] = (staged_restore, wrapper_backup.stat().st_mode & 0o777)
        transaction(updates, removals)
    prune_empty_parents(removals, stop_dirs)
    refresh_menu(entry)
    if restore_backup:
        print(f"Restored previous gsa-run from: {wrapper_backup}")
    print("Removed the local desktop install. Saved app data is unchanged.")


def build(debug=False):
    command = ["cargo", "build", "--locked", "--workspace", "--all-features",
               "--bin", "gsadvisor-desktop", "--bin", "gsa-run", "--bin", "gsadvisor",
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
    parser.add_argument("--cli-binary", type=Path, help="Optional path to gsadvisor CLI executable")
    parser.add_argument(
        "--no-path",
        action="store_true",
        help="Do not write ~/.config/environment.d PATH config or refresh the live session PATH",
    )
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--debug", action="store_true", help="Build a faster development binary")
    action.add_argument("--binary", type=Path, help="Install an existing executable without building")
    action.add_argument("--uninstall", action="store_true", help="Remove only this script's installed files")
    args = parser.parse_args()
    try:
        binary, entry = destinations(args.prefix)
        env_dropin = None if (args.prefix is not None or args.no_path) else env_dropin_destination()
        check_owned(
            binary,
            entry,
            wrapper_destination(binary),
            cli_destination(binary),
            allow_existing_wrapper=(not args.uninstall),
        )
        check_owned_env_dropin(env_dropin)
        if args.uninstall:
            uninstall(binary, entry, env_dropin=env_dropin)
        else:
            desktop_entry(binary)  # Reject unusable paths before spending time building.
            install(
                args.binary if args.binary else build(args.debug),
                binary,
                entry,
                wrapper_source=args.wrapper_binary,
                env_dropin=env_dropin,
                update_live_session=(env_dropin is not None),
                cli_source=args.cli_binary,
            )
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"Desktop installation failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
