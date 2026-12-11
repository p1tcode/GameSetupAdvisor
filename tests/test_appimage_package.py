"""AppImage packaging stages standalone gsa-run, validates inputs, and writes checksums."""
import importlib.util
import os
from pathlib import Path
import struct
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("package_appimage", ROOT / "scripts/package_appimage.py")
packager = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(packager)


class AppImagePackage(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="gsa-appimage-test-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.binaries = self.root / "bin"
        self.binaries.mkdir()
        elf = bytearray(64)
        elf[:6] = b"\x7fELF\x02\x01"
        struct.pack_into("<H", elf, 18, 62)
        for name in packager.BINARIES:
            path = self.binaries / name
            path.write_bytes(bytes(elf) + name.encode())
            path.chmod(0o755)

    def test_build_appimage_bundles_standalone_gsa_run_and_writes_checksum(self):
        record = self.root / "recorded.txt"
        fake_sharun = self.root / "quick-sharun"
        fake_sharun.write_text(
            "#!/bin/sh\n"
            "set -eu\n"
            f'RECORD="{record}"\n'
            'if [ "${1:-}" = "--make-appimage" ]; then\n'
            '  test -x "AppDir/share/gamesetupadvisor/gsa-run"\n'
            '  test -f "AppDir/usr/share/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml"\n'
            '  test -f "AppDir/LICENSE"\n'
            '  printf "fake-appimage" > "$OUTPATH/GameSetupAdvisor-anylinux-x86_64.AppImage"\n'
            '  chmod +x "$OUTPATH/GameSetupAdvisor-anylinux-x86_64.AppImage"\n'
            'else\n'
            '  mkdir -p AppDir/bin\n'
            '  printf "%s|%s|%s|%s|%s|%s\\n" "$DEPLOY_GTK" "$GTK_DIR" "$USE_HOST_DRIVERS" "$DEPLOY_OPENGL" "$DEPLOY_VULKAN" "$MAIN_BIN" > "$RECORD"\n'
            'fi\n',
            encoding="utf-8",
        )
        fake_sharun.chmod(0o755)

        out_dir = self.root / "dist"
        out_path, checksum_path, digest = packager.build_appimage(
            self.binaries,
            out_dir,
            fake_sharun,
            "0.2.0",
        )
        self.assertEqual(out_path.name, "GameSetupAdvisor-0.2.0-linux-x86_64.AppImage")
        self.assertTrue(out_path.is_file())
        self.assertTrue(os.access(out_path, os.X_OK))
        self.assertEqual(checksum_path.read_text(encoding="utf-8"), f"{digest}  {out_path.name}\n")
        self.assertEqual(record.read_text(encoding="utf-8").strip(), "1|gtk-4.0|1|0|0|gsadvisor-desktop")

    def test_rejects_invalid_version_and_mismatched_architectures(self):
        fake_sharun = self.root / "quick-sharun"
        fake_sharun.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        fake_sharun.chmod(0o755)
        with self.assertRaisesRegex(ValueError, "Invalid package version"):
            packager.build_appimage(self.binaries, self.root / "dist", fake_sharun, "../bad")

        arm_elf = bytearray(64)
        arm_elf[:6] = b"\x7fELF\x02\x01"
        struct.pack_into("<H", arm_elf, 18, 183)
        (self.binaries / "gsa-run").write_bytes(arm_elf)
        with self.assertRaisesRegex(ValueError, "mismatched CPU architectures"):
            packager.validate_inputs(self.binaries, "0.2.0")


if __name__ == "__main__":
    unittest.main()
