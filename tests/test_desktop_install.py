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

    def test_dev_launch_skips_validation_and_forwards_cli_arguments(self):
        fake_cargo = self.root / "cargo"
        fake_cargo.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$GSA_TEST_ARGS"\n')
        fake_cargo.chmod(0o755)
        log = self.root / "arguments"
        env = {**os.environ, "PATH": f"{self.root}:{os.environ['PATH']}", "GSA_TEST_ARGS": str(log)}
        for args, expected in [
            ([], ["run", "--locked", "--features", "desktop", "--bin", "gsadvisor-desktop"]),
            (["cli", "analyze", "key with spaces"], ["run", "--locked", "--bin", "gsadvisor", "--", "analyze", "key with spaces"]),
            (["cli"], ["run", "--locked", "--bin", "gsadvisor", "--", "--help"]),
        ]:
            subprocess.run([str(ROOT / "scripts/dev.sh"), *args], env=env, check=True)
            self.assertEqual(log.read_text().splitlines(), expected)
        result = subprocess.run([str(ROOT / "scripts/dev.sh"), "desktop", "unexpected"],
                                env=env, capture_output=True, check=False)
        self.assertEqual(result.returncode, 2)


if __name__ == "__main__":
    unittest.main()
