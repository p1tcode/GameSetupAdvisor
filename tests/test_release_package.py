"""Release archives contain reviewable payloads, deterministic bytes and notices."""
import importlib.util
import json
from pathlib import Path
import struct
import tarfile
import tempfile
import unittest
from unittest import mock


ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("package_release", ROOT / "scripts/package_release.py")
packager = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(packager)


class ReleasePackage(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="gsa-package-test-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.binaries = self.root / "bin"
        self.binaries.mkdir()
        elf = bytearray(64)
        elf[:6] = b"\x7fELF\x02\x01"
        struct.pack_into("<H", elf, 18, 62)
        for name in packager.BINARIES:
            path = self.binaries / name
            path.write_bytes(elf)
            path.chmod(0o755)
        crate = self.root / "private-cargo-location/dependency"
        crate.mkdir(parents=True)
        (crate / "LICENSE").write_text("Synthetic fixture license notice\n")
        (crate / "Cargo.toml").write_text("")
        self.metadata = {
            "packages": [{"id": "app", "name": "app", "version": "1"},
                         {"id": "dependency", "name": "dependency", "version": "1.0.0",
                          "manifest_path": str(crate / "Cargo.toml"), "license": "MIT"},
                         {"id": "test-only", "name": "test-only", "version": "1"}],
            "resolve": {"root": "app", "nodes": [
                {"id": "app", "deps": [
                    {"pkg": "dependency", "dep_kinds": [{"kind": None}]},
                    {"pkg": "test-only", "dep_kinds": [{"kind": "dev"}]}]},
                {"id": "dependency", "deps": []}, {"id": "test-only", "deps": []}]}}

    @mock.patch.object(packager, "runtime_requirements", return_value={"shared_libraries": ["libc.so.6"], "glibc_symbol_versions": ["2.38"]})
    def test_bundle_is_deterministic_hashes_payload_and_keeps_host_paths_out_of_manifest(self, _runtime):
        prefix, files = packager.package_files(self.binaries, self.metadata, "0.1.0-dev")
        manifest = json.loads(files["manifest.json"][0])
        self.assertNotIn(str(self.root), files["manifest.json"][0].decode())
        self.assertEqual([d["name"] for d in manifest["dependencies"]], ["dependency"])
        for name, information in manifest["files"].items():
            self.assertEqual(information["sha256"], packager.sha256(files[name][0]))
        a, b = self.root / "a.tar.gz", self.root / "b.tar.gz"
        packager.archive(a, prefix, files)
        packager.archive(b, prefix, dict(reversed(list(files.items()))))
        self.assertEqual(a.read_bytes(), b.read_bytes())
        with tarfile.open(a) as archive:
            self.assertTrue(all(member.isfile() and member.uid == member.gid == member.mtime == 0
                                for member in archive.getmembers()))
            self.assertEqual(archive.getmember(prefix + "/bin/gsadvisor").mode, 0o755)
            self.assertEqual(archive.getmember(prefix + "/bin/gsa-run").mode, 0o755)
            self.assertIn(prefix + "/licenses/dependency-1.0.0/LICENSE", archive.getnames())
            expected_assets = {
                f"data/applications/{packager.APP_ID}.desktop.in",
                f"data/icons/{packager.APP_ID}.svg",
                f"data/icons/{packager.APP_ID}-symbolic.svg",
                *(f"data/icons/{size}x{size}/{packager.APP_ID}.png" for size in (64, 128, 256, 512)),
                f"data/metainfo/{packager.APP_ID}.metainfo.xml",
            }
            self.assertTrue(expected_assets.issubset(set(packager.ASSETS)))
            for asset in expected_assets:
                member = archive.getmember(f"{prefix}/{asset}")
                self.assertEqual(member.mode, 0o644)
            extracted = self.root / "unpacked"
            archive.extractall(extracted, filter="data")
        self.assertEqual((extracted / prefix / "bin/gsadvisor").read_bytes(), (self.binaries / "gsadvisor").read_bytes())
        for asset in expected_assets:
            self.assertEqual((extracted / prefix / asset).read_bytes(), (ROOT / asset).read_bytes())

    def test_incomplete_license_payload_refuses_release(self):
        path = Path(self.metadata["packages"][1]["manifest_path"]).parent / "LICENSE"
        path.unlink()
        with self.assertRaisesRegex(ValueError, "notice review required"):
            packager.dependency_notices(self.metadata)
        outside = self.root / "outside-license"
        outside.write_text("outside")
        path.symlink_to(outside)
        with self.assertRaisesRegex(ValueError, "escapes its package"):
            packager.dependency_notices(self.metadata)

    def test_invalid_inputs_never_publish_a_partial_archive(self):
        archive = self.root / "result.tar.gz"
        with self.assertRaisesRegex(ValueError, "Unsafe archive member"):
            packager.archive(archive, "app", {"../../escape": (b"no", 0o644)})
        self.assertFalse(archive.exists())
        for invalid in (b"#!/bin/sh", b"\x7fELF\x01\x01" + bytes(100)):
            with self.assertRaises(ValueError):
                packager.elf_architecture(invalid)
        with self.assertRaises(ValueError):
            packager.archive(archive, "app", {}, -1)


if __name__ == "__main__":
    unittest.main()
