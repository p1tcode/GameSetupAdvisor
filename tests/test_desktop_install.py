"""Local install ownership, desktop quoting, and quick-launch contracts."""

import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock


ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("install_desktop", ROOT / "scripts/install_desktop.py")
installer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(installer)


class DesktopInstall(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="gsa-install-test-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.source = self.root / "desktop-binary"
        self.source.write_text("#!/bin/sh\nexit 0\n")
        self.source.chmod(0o755)
        self.binary, self.entry = installer.destinations(self.root / "local app")

    @mock.patch.object(installer, "refresh_menu")
    def test_install_update_and_uninstall_only_owned_files(self, _refresh):
        unrelated = self.root / "registration.json"
        unrelated.write_text("keep")
        installer.install(self.source, self.binary, self.entry)
        self.assertEqual(self.binary.read_bytes(), self.source.read_bytes())
        self.assertEqual(self.binary.stat().st_mode & 0o777, 0o755)
        self.assertEqual(self.entry.stat().st_mode & 0o777, 0o644)
        self.assertIn(f'Exec="{self.binary}"', self.entry.read_text())
        self.assertIn("Terminal=false", self.entry.read_text())
        self.assertIn(f"Icon={installer.APP_ID}", self.entry.read_text())
        assets = [self.entry.parent.parent / name for name in installer.ASSETS]
        self.assertTrue(all(path.is_file() for path in assets))
        self.source.write_text("#!/bin/sh\nexit 3\n")
        installer.install(self.source, self.binary, self.entry)
        self.assertEqual(subprocess.run([str(self.binary)], check=False).returncode, 3)
        installer.uninstall(self.binary, self.entry)
        installer.uninstall(self.binary, self.entry)
        self.assertFalse(self.binary.exists())
        self.assertFalse(self.entry.exists())
        self.assertFalse(any(path.exists() for path in assets))
        self.assertFalse(installer.asset_receipt(self.entry).exists())
        self.assertEqual(unrelated.read_text(), "keep")

    @mock.patch.object(installer, "refresh_menu")
    def test_legacy_install_migrates_without_removing_saved_data(self, _refresh):
        self.binary.parent.mkdir(parents=True)
        self.binary.write_bytes(self.source.read_bytes())
        self.entry.parent.mkdir(parents=True)
        self.entry.write_text(installer.desktop_entry(self.binary).replace(installer.APP_ID + "\nTerminal", "input-gaming\nTerminal"))
        saved = self.entry.parent.parent / "gamesetupadvisor/snapshots/private.json"
        saved.parent.mkdir(parents=True)
        saved.write_text("private capture")
        installer.install(self.source, self.binary, self.entry)
        installer.uninstall(self.binary, self.entry)
        self.assertEqual(saved.read_text(), "private capture")

    @mock.patch.object(installer, "refresh_menu")
    def test_modified_assets_and_invalid_receipts_are_preserved(self, _refresh):
        installer.install(self.source, self.binary, self.entry)
        asset = self.entry.parent.parent / next(iter(installer.ASSETS))
        asset.write_text("user modification")
        for action in (lambda: installer.install(self.source, self.binary, self.entry),
                       lambda: installer.uninstall(self.binary, self.entry)):
            with self.assertRaisesRegex(ValueError, "unowned or modified"):
                action()
        self.assertEqual(asset.read_text(), "user modification")
        receipt = installer.asset_receipt(self.entry)
        receipt.write_text(json.dumps({"schema": 1, "app_id": installer.APP_ID,
                                       "files": {"../../outside": "untrusted"}}))
        with self.assertRaisesRegex(ValueError, "Unrecognized install receipt"):
            installer.uninstall(self.binary, self.entry)
        self.assertTrue(self.binary.exists())

    @mock.patch.object(installer, "refresh_menu")
    def test_failed_update_rolls_back_binary_menu_assets_and_receipt(self, _refresh):
        installer.install(self.source, self.binary, self.entry)
        paths = [self.binary, self.entry, installer.asset_receipt(self.entry),
                 *(self.entry.parent.parent / name for name in installer.ASSETS)]
        previous = {path: path.read_bytes() for path in paths}
        self.source.write_text("#!/bin/sh\nexit 9\n")
        original = installer.replace_file

        def fail_entry_once(source, destination, mode):
            if destination == self.entry:
                raise OSError("injected write failure")
            original(source, destination, mode)

        with mock.patch.object(installer, "replace_file", side_effect=fail_entry_once):
            with self.assertRaisesRegex(OSError, "injected write failure"):
                installer.install(self.source, self.binary, self.entry)
        self.assertEqual(previous, {path: path.read_bytes() for path in paths})

    @mock.patch.object(installer, "refresh_menu")
    def test_asset_symlink_never_changes_its_target(self, _refresh):
        installer.install(self.source, self.binary, self.entry)
        asset = self.entry.parent.parent / next(iter(installer.ASSETS))
        asset.unlink()
        target = self.root / "unrelated"
        target.write_text("keep")
        asset.symlink_to(target)
        with self.assertRaisesRegex(ValueError, "non-regular install asset"):
            installer.uninstall(self.binary, self.entry)
        self.assertEqual(target.read_text(), "keep")

    def test_refuses_unknown_files_and_symlinks(self):
        self.binary.parent.mkdir(parents=True)
        self.binary.write_text("unrelated executable")
        for action in (lambda: installer.install(self.source, self.binary, self.entry),
                       lambda: installer.uninstall(self.binary, self.entry)):
            with self.assertRaisesRegex(ValueError, "not managed"):
                action()
        self.assertEqual(self.binary.read_text(), "unrelated executable")
        self.binary.unlink()
        self.binary.symlink_to(self.source)
        with self.assertRaisesRegex(ValueError, "non-regular"):
            installer.install(self.source, self.binary, self.entry)
        self.assertEqual(self.source.read_text(), "#!/bin/sh\nexit 0\n")

    def test_exec_escaping(self):
        entry = installer.desktop_entry(Path('/tmp/app "quoted" $cash `tick` \\slash/bin/app'))
        command = next(line[5:] for line in entry.splitlines() if line.startswith("Exec="))
        self.assertEqual(command, r'"/tmp/app \\"quoted\\" \\$cash \\`tick\\` \\\\slash/bin/app"')
        for invalid in ("/tmp/app=oops", "/tmp/app%name", "/tmp/app\nInjected=true", "/tmp/app\tname"):
            with self.assertRaises(ValueError):
                installer.desktop_entry(Path(invalid))

    @mock.patch.object(installer, "refresh_menu")
    def test_install_auto_discovers_and_uninstalls_gsa_run_wrapper(self, _refresh):
        sibling_wrapper = self.source.parent / "gsa-run"
        sibling_wrapper.write_text("#!/bin/sh\nexit 0\n")
        sibling_wrapper.chmod(0o755)
        installed_wrapper = installer.wrapper_destination(self.binary)
        installer.install(self.source, self.binary, self.entry)
        self.assertTrue(installed_wrapper.is_file())
        self.assertEqual(installed_wrapper.read_bytes(), sibling_wrapper.read_bytes())
        self.assertEqual(installed_wrapper.stat().st_mode & 0o777, 0o755)
        installer.uninstall(self.binary, self.entry)
        self.assertFalse(installed_wrapper.exists())

    def test_default_destinations_respect_xdg_data_home(self):
        with mock.patch.object(Path, "home", return_value=self.root), mock.patch.dict(
                os.environ, {"XDG_DATA_HOME": str(self.root / "data")}, clear=True):
            binary, entry = installer.destinations()
        self.assertEqual(binary, self.root / ".local/bin/gsadvisor-desktop")
        self.assertEqual(entry.parent, self.root / "data/applications")

    def test_env_dropin_destination_respects_xdg_config_home(self):
        with mock.patch.object(Path, "home", return_value=self.root), mock.patch.dict(
                os.environ, {"XDG_CONFIG_HOME": str(self.root / "cfg")}, clear=True):
            dropin = installer.env_dropin_destination()
        self.assertEqual(dropin, self.root / "cfg/environment.d" / installer.ENV_DROPIN_NAME)
        with mock.patch.object(Path, "home", return_value=self.root), mock.patch.dict(
                os.environ, {}, clear=True):
            dropin_default = installer.env_dropin_destination()
        self.assertEqual(dropin_default, self.root / ".config/environment.d" / installer.ENV_DROPIN_NAME)

    @mock.patch.object(installer, "refresh_menu")
    def test_install_manages_environment_d_dropin_ownership_and_uninstall(self, _refresh):
        dropin = self.root / "config/environment.d" / installer.ENV_DROPIN_NAME
        with mock.patch.object(installer, "is_plasma_present", return_value=True), mock.patch.object(
            installer, "refresh_session_path", return_value="updated"
        ) as refresh_path:
            installer.install(
                self.source,
                self.binary,
                self.entry,
                env_dropin=dropin,
                update_live_session=True,
            )
        refresh_path.assert_called_once_with(self.binary.parent)
        plasma_env = installer.plasma_env_destination(dropin)
        self.assertTrue(dropin.is_file())
        self.assertEqual(dropin.stat().st_mode & 0o777, 0o644)
        self.assertTrue(plasma_env.is_file())
        self.assertEqual(plasma_env.stat().st_mode & 0o777, 0o755)
        text = dropin.read_text()
        self.assertIn(installer.ENV_MARKER, text)
        self.assertIn(f"PATH={self.binary.parent}${{PATH:+:$PATH}}", text)
        plasma_text = plasma_env.read_text()
        self.assertIn(installer.ENV_MARKER, plasma_text)
        self.assertIn(f'export PATH="{self.binary.parent}${{PATH:+:$PATH}}"', plasma_text)

        # Unmanaged drop-in or symlink must be refused on both install and uninstall.
        dropin.write_text("PATH=/custom/bin:$PATH\n")
        for action in (
            lambda: installer.install(self.source, self.binary, self.entry, env_dropin=dropin),
            lambda: installer.uninstall(self.binary, self.entry, env_dropin=dropin),
        ):
            with self.assertRaisesRegex(ValueError, "not managed"):
                action()
        self.assertEqual(dropin.read_text(), "PATH=/custom/bin:$PATH\n")

        target = self.root / "keep-env"
        target.write_text("keep")
        dropin.unlink()
        dropin.symlink_to(target)
        with self.assertRaisesRegex(ValueError, "non-regular"):
            installer.uninstall(self.binary, self.entry, env_dropin=dropin)
        self.assertEqual(target.read_text(), "keep")

        # Restore managed drop-in and verify clean uninstall removes both PATH files and empty dirs.
        dropin.unlink()
        with mock.patch.object(installer, "is_plasma_present", return_value=True):
            installer.install(self.source, self.binary, self.entry, env_dropin=dropin)
        installer.uninstall(self.binary, self.entry, env_dropin=dropin)
        self.assertFalse(dropin.exists())
        self.assertFalse(plasma_env.exists())
        self.assertFalse(dropin.parent.exists())
        self.assertFalse(plasma_env.parent.parent.exists())

    @mock.patch.object(installer, "refresh_menu")
    def test_plasma_env_script_skipped_when_plasma_absent(self, _refresh):
        dropin = self.root / "config/environment.d" / installer.ENV_DROPIN_NAME
        plasma_env = installer.plasma_env_destination(dropin)
        with mock.patch.dict(os.environ, {}, clear=True), mock.patch.object(
            installer.shutil, "which", return_value=None
        ):
            self.assertFalse(installer.is_plasma_present(dropin))
            installer.install(self.source, self.binary, self.entry, env_dropin=dropin)
        self.assertTrue(dropin.is_file())
        self.assertFalse(plasma_env.exists())
        installer.uninstall(self.binary, self.entry, env_dropin=dropin)
        self.assertFalse(dropin.exists())
        self.assertFalse(dropin.parent.exists())

    @mock.patch.object(installer, "refresh_menu")
    def test_install_handles_existing_appimage_gsa_run_without_error(self, _refresh):
        sibling_wrapper = self.source.parent / "gsa-run"
        sibling_wrapper.write_bytes(b"\x7fELF" + b"\x00" * 60 + b"new-native-gsa-run")
        sibling_wrapper.chmod(0o755)
        installed_wrapper = installer.wrapper_destination(self.binary)
        installed_wrapper.parent.mkdir(parents=True, exist_ok=True)
        # Case 1: Existing AppImage ELF gsa-run is replaced cleanly without leaving a .bak file.
        installed_wrapper.write_bytes(b"\x7fELF" + b"\x00" * 60 + b"gsa-run")
        installed_wrapper.chmod(0o755)
        with self.assertRaisesRegex(ValueError, "not managed"):
            installer.uninstall(self.binary, self.entry)
        installer.install(self.source, self.binary, self.entry)
        self.assertEqual(installed_wrapper.read_bytes(), sibling_wrapper.read_bytes())
        self.assertFalse(installed_wrapper.with_name("gsa-run.bak").exists())
        installer.uninstall(self.binary, self.entry)

        # Case 2: Unrecognized regular file at gsa-run is safely backed up before overwriting,
        # and uninstalling restores the backed-up gsa-run and cleans up gsa-run.bak.
        installed_wrapper.parent.mkdir(parents=True, exist_ok=True)
        installed_wrapper.write_text("#!/bin/sh\necho custom\n")
        installed_wrapper.chmod(0o755)
        installer.install(self.source, self.binary, self.entry)
        self.assertEqual(installed_wrapper.read_bytes(), sibling_wrapper.read_bytes())
        backup = installed_wrapper.with_name("gsa-run.bak")
        self.assertTrue(backup.is_file())
        self.assertEqual(backup.read_text(), "#!/bin/sh\necho custom\n")
        installer.uninstall(self.binary, self.entry)
        self.assertTrue(installed_wrapper.is_file())
        self.assertEqual(installed_wrapper.read_text(), "#!/bin/sh\necho custom\n")
        self.assertFalse(backup.exists())

        # Case 3: When install_desktop.py did NOT install gsa-run, uninstall preserves an
        # existing unmanaged gsa-run binary; reinstalling WITH gsa-run backs it up and
        # restores it on uninstall instead of silently clobbering it.
        sibling_wrapper.unlink()
        installer.install(self.source, self.binary, self.entry)
        sibling_wrapper.write_bytes(b"\x7fELF" + b"\x00" * 60 + b"new-native-gsa-run")
        sibling_wrapper.chmod(0o755)
        installer.install(self.source, self.binary, self.entry)
        self.assertTrue(backup.is_file())
        self.assertEqual(backup.read_text(), "#!/bin/sh\necho custom\n")
        installer.uninstall(self.binary, self.entry)
        self.assertTrue(installed_wrapper.is_file())
        self.assertEqual(installed_wrapper.read_text(), "#!/bin/sh\necho custom\n")
        self.assertFalse(backup.exists())

    @mock.patch.object(installer, "refresh_menu")
    def test_upgrade_accepts_subset_receipt_and_rejects_unknown_keys(self, _refresh):
        installer.install(self.source, self.binary, self.entry)
        receipt = installer.asset_receipt(self.entry)
        doc = json.loads(receipt.read_text())
        # Simulate an older install receipt missing a newly added asset (removed from disk).
        assets = list(installer.ASSETS)
        removed_asset = assets[1]
        (self.entry.parent.parent / removed_asset).unlink()
        doc["files"].pop(removed_asset)
        receipt.write_text(json.dumps(doc))
        installer.install(self.source, self.binary, self.entry)
        self.assertTrue((self.entry.parent.parent / removed_asset).is_file())

        # Unrecognized key in receipt (even non-traversal) must still be refused.
        doc = json.loads(receipt.read_text())
        doc["files"]["icons/unknown.svg"] = "0" * 64
        receipt.write_text(json.dumps(doc))
        with self.assertRaisesRegex(ValueError, "Unrecognized install receipt"):
            installer.install(self.source, self.binary, self.entry)

    @mock.patch.object(installer, "refresh_menu")
    def test_install_auto_discovers_cli_and_uninstall_prunes_empty_dirs(self, _refresh):
        sibling_cli = self.source.parent / "gsadvisor"
        sibling_cli.write_text("#!/bin/sh\nexit 0\n")
        sibling_cli.chmod(0o755)
        installed_cli = installer.cli_destination(self.binary)
        installer.install(self.source, self.binary, self.entry)
        self.assertTrue(installed_cli.is_file())
        self.assertEqual(installed_cli.stat().st_mode & 0o777, 0o755)
        installer.uninstall(self.binary, self.entry)
        self.assertFalse(installed_cli.exists())
        self.assertFalse(self.binary.parent.exists())
        self.assertFalse(self.entry.parent.exists())
        self.assertFalse((self.entry.parent.parent / "icons").exists())
        self.assertFalse((self.entry.parent.parent / "metainfo").exists())
        self.assertFalse(installer.asset_receipt(self.entry).parent.exists())

    def test_refresh_menu_invokes_update_desktop_database_and_gtk_update_icon_cache(self):
        icon_dir = self.entry.parent.parent / "icons/hicolor"
        icon_dir.mkdir(parents=True)
        self.entry.parent.mkdir(parents=True)
        calls = []

        def fake_which(name):
            if name in ("update-desktop-database", "gtk-update-icon-cache"):
                return f"/usr/bin/{name}"
            return None

        def fake_run(cmd, **kwargs):
            calls.append(cmd)
            return subprocess.CompletedProcess(cmd, 0)

        with mock.patch.object(installer.shutil, "which", side_effect=fake_which), mock.patch.object(
            installer.subprocess, "run", side_effect=fake_run
        ):
            installer.refresh_menu(self.entry)

        self.assertEqual(
            calls,
            [
                ["/usr/bin/update-desktop-database", str(self.entry.parent)],
                ["/usr/bin/gtk-update-icon-cache", "-f", "-t", "-q", str(icon_dir)],
            ],
        )

    def test_refresh_session_path_updates_live_systemd_and_dbus_without_duplicates(self):
        bin_dir = self.root / "local-bin"
        calls = []

        def fake_run(cmd, **kwargs):
            calls.append((cmd, kwargs.get("env")))
            if "show-environment" in cmd:
                return subprocess.CompletedProcess(cmd, 0, stdout="HOME=/tmp\nPATH=/usr/bin:/bin\n", stderr="")
            return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

        with mock.patch.object(
            installer.shutil,
            "which",
            side_effect=lambda name: f"/usr/bin/{name}" if name in ("systemctl", "dbus-update-activation-environment") else None,
        ), mock.patch.object(installer.subprocess, "run", side_effect=fake_run):
            status = installer.refresh_session_path(bin_dir)

        self.assertEqual(status, "updated")
        self.assertEqual(
            calls[1][0],
            ["/usr/bin/systemctl", "--user", "set-environment", f"PATH={bin_dir}:/usr/bin:/bin"],
        )
        self.assertEqual(
            calls[2][0],
            ["/usr/bin/dbus-update-activation-environment", "--systemd", "PATH"],
        )
        self.assertEqual(calls[2][1]["PATH"], f"{bin_dir}:/usr/bin:/bin")

        # If bin_dir is already on systemd --user PATH, no set-environment call is issued.
        calls.clear()
        with mock.patch.object(
            installer.shutil,
            "which",
            side_effect=lambda name: f"/usr/bin/{name}" if name == "systemctl" else None,
        ), mock.patch.object(
            installer.subprocess,
            "run",
            return_value=subprocess.CompletedProcess([], 0, stdout=f"PATH={bin_dir}:/usr/bin\n", stderr=""),
        ):
            status_existing = installer.refresh_session_path(bin_dir)
        self.assertEqual(status_existing, "already_set")

        # Missing tools fall back cleanly without raising.
        with mock.patch.object(installer.shutil, "which", return_value=None):
            self.assertEqual(installer.refresh_session_path(bin_dir), "persisted_only")

    def test_dev_launch_skips_validation_and_forwards_cli_arguments(self):
        fake_cargo = self.root / "cargo"
        fake_cargo.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$GSA_TEST_ARGS"\n')
        fake_cargo.chmod(0o755)
        log = self.root / "arguments"
        env = {**os.environ, "PATH": f"{self.root}:{os.environ['PATH']}", "GSA_TEST_ARGS": str(log)}
        for args, expected in [
            ([], ["run", "--locked", "-p", "gsa-desktop", "--features", "desktop", "--bin", "gsadvisor-desktop"]),
            (["cli", "analyze", "key with spaces"], ["run", "--locked", "-p", "gsa-cli", "--bin", "gsadvisor", "--", "analyze", "key with spaces"]),
            (["cli"], ["run", "--locked", "-p", "gsa-cli", "--bin", "gsadvisor", "--", "--help"]),
        ]:
            subprocess.run([str(ROOT / "scripts/dev.sh"), *args], env=env, check=True)
            self.assertEqual(log.read_text().splitlines(), expected)
        result = subprocess.run([str(ROOT / "scripts/dev.sh"), "desktop", "unexpected"],
                                env=env, capture_output=True, check=False)
        self.assertEqual(result.returncode, 2)

    def test_desktop_entry_renders_from_shared_template_and_includes_all_icons(self):
        template_text = (ROOT / "data/applications/io.github.p1tcode.GameSetupAdvisor.desktop.in").read_text(encoding="utf-8")
        self.assertIn("Exec=@EXEC@", template_text)
        rendered = installer.desktop_entry(self.binary)
        self.assertNotIn("@EXEC@", rendered)
        for key in ("Name=", "GenericName=", "Comment=", "Icon=", "Categories=", "Keywords=", "StartupWMClass="):
            expected_line = next(line for line in template_text.splitlines() if line.startswith(key))
            self.assertIn(expected_line, rendered.splitlines())
        self.assertIn(installer.MARKER, rendered.splitlines())
        expected_icons = {
            f"icons/hicolor/scalable/apps/{installer.APP_ID}.svg",
            f"icons/hicolor/symbolic/apps/{installer.APP_ID}-symbolic.svg",
            *(f"icons/hicolor/{size}x{size}/apps/{installer.APP_ID}.png" for size in (64, 128, 256, 512)),
        }
        self.assertTrue(expected_icons.issubset(set(installer.ASSETS)))
        for asset_path in installer.ASSETS.values():
            self.assertTrue(asset_path.is_file(), f"Missing asset: {asset_path}")


if __name__ == "__main__":
    unittest.main()
