"""AppImage packaging stages standalone gsa-run, license notices, validates inputs, and writes checksums."""
import importlib.util
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from unittest import mock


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

        crate = self.root / "vendor/dep"
        crate.mkdir(parents=True)
        (crate / "LICENSE").write_text("Synthetic Cargo crate license\n", encoding="utf-8")
        (crate / "Cargo.toml").write_text("", encoding="utf-8")
        self.metadata = {
            "packages": [
                {"id": "app", "name": "app", "version": "0.2.0"},
                {
                    "id": "dep",
                    "name": "dep",
                    "version": "1.2.3",
                    "manifest_path": str(crate / "Cargo.toml"),
                    "license": "MIT",
                },
                {"id": "dev-dep", "name": "dev-dep", "version": "9.9.9"},
            ],
            "resolve": {
                "root": "app",
                "nodes": [
                    {
                        "id": "app",
                        "deps": [
                            {"pkg": "dep", "dep_kinds": [{"kind": None}]},
                            {"pkg": "dev-dep", "dep_kinds": [{"kind": "dev"}]},
                        ],
                    },
                    {"id": "dep", "deps": []},
                    {"id": "dev-dep", "deps": []},
                ],
            },
        }

    def test_build_appimage_bundles_standalone_gsa_run_notices_and_writes_checksum(self):
        record = self.root / "recorded.txt"
        sys_root = self.root / "sysroot"
        host_lib_dir = sys_root / "usr/lib/x86_64-linux-gnu"
        host_lib_dir.mkdir(parents=True)
        (host_lib_dir / "libgtk-4.so.1").write_bytes(b"\x7fELF")
        (host_lib_dir / "libadwaita-1.so.0").write_bytes(b"\x7fELF")
        doc_root = sys_root / "usr/share/doc"
        (doc_root / "libgtk-4-1").mkdir(parents=True)
        (doc_root / "libgtk-4-1/copyright").write_text(
            "GTK 4 copyright\nLicense: LGPL-2.1+\nSee /usr/share/common-licenses/LGPL-2.1\n",
            encoding="utf-8",
        )
        (doc_root / "libadwaita-1-0").mkdir(parents=True)
        (doc_root / "libadwaita-1-0/copyright").write_text(
            "libadwaita copyright\nLicense: LGPL-2.1+\nSee /usr/share/common-licenses/LGPL-2.1\n",
            encoding="utf-8",
        )
        common_root = sys_root / "usr/share/common-licenses"
        common_root.mkdir(parents=True)
        (common_root / "LGPL-2.1").write_text("GNU LESSER GENERAL PUBLIC LICENSE Version 2.1\n", encoding="utf-8")

        fake_sharun = self.root / "quick-sharun"
        fake_sharun.write_text(
            "#!/bin/sh\n"
            "set -eu\n"
            f'RECORD="{record}"\n'
            'if [ "${1:-}" = "--make-appimage" ]; then\n'
            '  test -x "AppDir/share/gamesetupadvisor/gsa-run"\n'
            '  test -f "AppDir/bin/10-gsa-renderer.hook"\n'
            '  grep -q "GSK_RENDERER=cairo" "AppDir/bin/10-gsa-renderer.hook"\n'
            '  grep -q "GDK_DEBUG=gl-disable,vulkan-disable" "AppDir/bin/10-gsa-renderer.hook"\n'
            '  grep -q "GDK_DISABLE=gl,vulkan" "AppDir/bin/10-gsa-renderer.hook"\n'
            '  test ! -e "AppDir/lib/sharun-preload/cross-libc-dlopen.so"\n'
            '  test -f "AppDir/usr/share/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml"\n'
            '  test -f "AppDir/usr/share/icons/hicolor/scalable/apps/io.github.p1tcode.GameSetupAdvisor.svg"\n'
            '  test -f "AppDir/usr/share/icons/hicolor/symbolic/apps/io.github.p1tcode.GameSetupAdvisor-symbolic.svg"\n'
            '  test -f "AppDir/usr/share/icons/hicolor/64x64/apps/io.github.p1tcode.GameSetupAdvisor.png"\n'
            '  test -f "AppDir/usr/share/icons/hicolor/128x128/apps/io.github.p1tcode.GameSetupAdvisor.png"\n'
            '  test -f "AppDir/usr/share/icons/hicolor/256x256/apps/io.github.p1tcode.GameSetupAdvisor.png"\n'
            '  test -f "AppDir/usr/share/icons/hicolor/512x512/apps/io.github.p1tcode.GameSetupAdvisor.png"\n'
            '  test -f "AppDir/LICENSE"\n'
            '  test -f "AppDir/usr/share/doc/gamesetupadvisor/LICENSE"\n'
            '  test -f "AppDir/usr/share/doc/gamesetupadvisor/THIRD-PARTY-NOTICES.txt"\n'
            '  test -f "AppDir/usr/share/doc/gamesetupadvisor/LICENSES/cargo/dep-1.2.3/LICENSE"\n'
            '  test ! -e "AppDir/usr/share/doc/gamesetupadvisor/LICENSES/cargo/dev-dep-9.9.9"\n'
            '  test -f "AppDir/usr/share/doc/gamesetupadvisor/LICENSES/system/libgtk-4-1/copyright"\n'
            '  test -f "AppDir/usr/share/doc/gamesetupadvisor/LICENSES/system/libadwaita-1-0/copyright"\n'
            '  test -f "AppDir/usr/share/doc/gamesetupadvisor/LICENSES/common/LGPL-2.1"\n'
            '  grep -q "LGPL-2.1-or-later" "AppDir/usr/share/doc/gamesetupadvisor/THIRD-PARTY-NOTICES.txt"\n'
            '  grep -q "libgtk-4.so.1" "AppDir/usr/share/doc/gamesetupadvisor/THIRD-PARTY-NOTICES.txt"\n'
            '  printf "fake-appimage" > "$OUTPATH/GameSetupAdvisor-anylinux-x86_64.AppImage"\n'
            '  chmod +x "$OUTPATH/GameSetupAdvisor-anylinux-x86_64.AppImage"\n'
            'else\n'
            '  mkdir -p AppDir/bin AppDir/shared/lib AppDir/lib/sharun-preload\n'
            '  printf "\\177ELF" > AppDir/lib/sharun-preload/cross-libc-dlopen.so\n'
            '  printf "CROSS_LIBC_DLOPEN_ROOT=x\\n" > AppDir/.env\n'
            '  printf "\\177ELF" > AppDir/shared/lib/libgtk-4.so.1\n'
            '  printf "\\177ELF" > AppDir/shared/lib/libadwaita-1.so.0\n'
            '  printf "%s|%s|%s|%s|%s|%s\\n" "$DEPLOY_GTK" "$GTK_DIR" "$USE_HOST_DRIVERS" "$DEPLOY_OPENGL" "$DEPLOY_VULKAN" "$MAIN_BIN" > "$RECORD"\n'
            'fi\n',
            encoding="utf-8",
        )
        fake_sharun.chmod(0o755)

        def fake_dpkg_for_paths(host_paths):
            out = {}
            if "libgtk-4.so.1" in host_paths:
                out["libgtk-4.so.1"] = "libgtk-4-1:amd64"
            if "libadwaita-1.so.0" in host_paths:
                out["libadwaita-1.so.0"] = "libadwaita-1-0:amd64"
            return out

        out_dir = self.root / "dist"
        with mock.patch.object(
            packager, "resolve_host_library_paths",
            return_value={
                "libgtk-4.so.1": host_lib_dir / "libgtk-4.so.1",
                "libadwaita-1.so.0": host_lib_dir / "libadwaita-1.so.0",
            },
        ), mock.patch.object(packager, "_dpkg_packages_for_paths", side_effect=fake_dpkg_for_paths):
            out_path, checksum_path, digest = packager.build_appimage(
                self.binaries,
                out_dir,
                fake_sharun,
                "0.2.0",
                metadata=self.metadata,
                doc_root=doc_root,
                common_licenses_root=common_root,
                licenses_root=sys_root / "usr/share/licenses",
                lib_dirs=(host_lib_dir,),
            )
        self.assertEqual(out_path.name, "GameSetupAdvisor-0.2.0-linux-x86_64.AppImage")
        self.assertTrue(out_path.is_file())
        self.assertTrue(os.access(out_path, os.X_OK))
        self.assertEqual(checksum_path.read_text(encoding="utf-8"), f"{digest}  {out_path.name}\n")
        self.assertEqual(record.read_text(encoding="utf-8").strip(), "1|gtk-4.0|0|0|0|gsadvisor-desktop")

    def test_bundled_shared_libraries_require_system_notices(self):
        empty_root = self.root / "empty-sys"
        empty_root.mkdir()
        with mock.patch.object(packager, "resolve_host_library_paths", return_value={}), mock.patch.object(
            packager, "_dpkg_packages_for_paths", return_value={}
        ), mock.patch.object(packager, "_pacman_packages_for_paths", return_value={}), mock.patch.object(
            packager, "_rpm_packages_for_paths", return_value={}
        ):
            with self.assertRaisesRegex(ValueError, "LGPL license notices"):
                packager.collect_system_library_notices(
                    ["libgtk-4.so.1"],
                    doc_root=empty_root / "doc",
                    common_licenses_root=empty_root / "common",
                    licenses_root=empty_root / "licenses",
                    lib_dirs=(),
                )

    def test_common_licenses_alone_fail_without_per_package_notices(self):
        sys_root = self.root / "common-only-sys"
        common_root = sys_root / "common-licenses"
        common_root.mkdir(parents=True)
        (common_root / "LGPL-2.1").write_text("GNU LESSER GENERAL PUBLIC LICENSE Version 2.1\n", encoding="utf-8")
        spdx_root = sys_root / "licenses/spdx"
        spdx_root.mkdir(parents=True)
        (spdx_root / "LGPL-2.1-only.txt").write_text("LGPL-2.1-only\n", encoding="utf-8")
        with mock.patch.object(packager, "resolve_host_library_paths", return_value={}), mock.patch.object(
            packager, "_dpkg_packages_for_paths", return_value={}
        ), mock.patch.object(packager, "_pacman_packages_for_paths", return_value={}), mock.patch.object(
            packager, "_rpm_packages_for_paths", return_value={}
        ):
            with self.assertRaisesRegex(ValueError, "per-package.*LGPL license notices"):
                packager.collect_system_library_notices(
                    ["libgtk-4.so.1"],
                    doc_root=sys_root / "doc",
                    common_licenses_root=common_root,
                    licenses_root=sys_root / "licenses",
                    lib_dirs=(),
                )

    def test_rejects_invalid_version_and_mismatched_architectures(self):
        fake_sharun = self.root / "quick-sharun"
        fake_sharun.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        fake_sharun.chmod(0o755)
        with self.assertRaisesRegex(ValueError, "Invalid package version"):
            packager.build_appimage(
                self.binaries, self.root / "dist", fake_sharun, "../bad", metadata=self.metadata
            )

        arm_elf = bytearray(64)
        arm_elf[:6] = b"\x7fELF\x02\x01"
        struct.pack_into("<H", arm_elf, 18, 183)
        (self.binaries / "gsa-run").write_bytes(arm_elf)
        with self.assertRaisesRegex(ValueError, "mismatched CPU architectures"):
            packager.validate_inputs(self.binaries, "0.2.0")

    def test_desktop_entry_renders_from_shared_template(self):
        template_text = (ROOT / "data/applications/io.github.p1tcode.GameSetupAdvisor.desktop.in").read_text(encoding="utf-8")
        rendered = packager.desktop_entry()
        self.assertEqual(rendered, template_text.replace("Exec=@EXEC@", "Exec=gsadvisor-desktop", 1))
        self.assertNotIn("@EXEC@", rendered)


if __name__ == "__main__":
    unittest.main()
