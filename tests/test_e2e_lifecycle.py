"""Opaque-box E2E tests for R4 Safety Boundary, Guard, Worker Lifecycle & inotify (F6, Tier 1-4).

Compatible with `python3 -I -B -m unittest discover -s tests -p "test_e2e_*.py" -v`.
"""

from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import time
import unittest

_FIXTURE_PATH = Path(__file__).resolve().with_name("e2e_py_fixtures.py")
_SPEC = importlib.util.spec_from_file_location("e2e_py_fixtures", _FIXTURE_PATH)
assert _SPEC is not None and _SPEC.loader is not None
fx = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(fx)


_BRIDGE: fx.XvfbBridge | None = None


def _get_bridge() -> fx.XvfbBridge:
    global _BRIDGE
    if _BRIDGE is None:
        _BRIDGE = fx.XvfbBridge()
    return _BRIDGE


def tearDownModule() -> None:
    global _BRIDGE
    if _BRIDGE is not None:
        _BRIDGE.shutdown()
        _BRIDGE = None


class TestLifecycleTier1F6(unittest.TestCase):
    """Tier 1: Core R4 safety boundary & guard contracts (F6)."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.gsadvisor = fx.resolve_binary("gsadvisor")
        cls.gamesetupadvisor = fx.resolve_binary("gamesetupadvisor")
        cls.desktop = fx.resolve_binary("gsadvisor-desktop")

    def _assert_host_visibility_fail_closed(
        self,
        res: subprocess.CompletedProcess[str],
        sandbox: Path,
        before_outside: dict,
        watch: fx.ReadWatch | None = None,
        *,
        is_inspect: bool = False,
        is_snapshot: bool = False,
    ) -> None:
        if fx.require_live_host():
            self.fail(
                "GSA_REQUIRE_LIVE_HOST=1 is set, but guard returned host_visibility"
            )
        self.assertEqual(res.returncode, 4, res.stderr)
        payload = json.loads(res.stdout)
        rep = payload["capture"]["report"] if is_snapshot else payload
        self.assertEqual(rep["status"], "blocked")
        self.assertEqual(rep["guard"]["state"], "blocked")
        self.assertEqual(rep["guard"]["reason"], "host_visibility")
        if is_inspect:
            self.assertEqual(rep["files"], [])
        else:
            self.assertEqual(rep["inspection"]["binaries"], [])
            self.assertEqual(rep["evidence"]["observations"], [])
        if watch is not None:
            self.assertEqual(watch.opened_paths(), [])
        if before_outside is not None:
            self.assertEqual(fx.outside_xdg_fingerprint(sandbox), before_outside)

    def test_t1_f6_inotify_discover_never_opens_game_files(self) -> None:
        with fx.make_temp_dir("gsa-t1-disc-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game, key, _ = fx.build_steam_game(sandbox, with_dlss=True)
            watched = [game / "synthetic.exe", game / "dxvk.conf", game / "nvngx_dlss.dll"]
            before = fx.outside_xdg_fingerprint(sandbox)
            watch = fx.ReadWatch(watched)
            try:
                res = fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sandbox)
                self.assertEqual(res.returncode, 0, res.stderr)
                self.assertEqual(res.stderr, "")
                data = json.loads(res.stdout)
                self.assertIn(key, [g["key"] for g in data["games"]])
                self.assertEqual(watch.opened_paths(), [], "discover opened game content")
                self.assertEqual(fx.outside_xdg_fingerprint(sandbox), before)
            finally:
                watch.close()

    def test_t1_f6_inotify_check_never_opens_game_files(self) -> None:
        with fx.make_temp_dir("gsa-t1-chk-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game_dir = sandbox / "manual_game"
            game_dir.mkdir()
            pe = (fx.ROOT / "tests/fixtures/pe/pe64.bin").read_bytes()
            exe = game_dir / "game.exe"
            exe.write_bytes(pe)
            cfg = game_dir / "dxvk.conf"
            cfg.write_text("dxgi.maxFrameLatency = 2\n")
            reg = fx.run_cli(
                self.gamesetupadvisor,
                ["register", "manual-test", "--path", str(game_dir), "--env", "PROTON_USE_WINED3D=1"],
                env,
                sandbox,
            )
            self.assertEqual(reg.returncode, 0, reg.stderr)
            before = fx.outside_xdg_fingerprint(sandbox)
            watch = fx.ReadWatch([exe, cfg])
            try:
                res = fx.run_cli(self.gamesetupadvisor, ["check", "manual-test", "--json"], env, sandbox)
                self.assertEqual(res.returncode, 3, res.stderr)
                self.assertEqual(watch.opened_paths(), [], "check opened game content")
                self.assertEqual(fx.outside_xdg_fingerprint(sandbox), before)
            finally:
                watch.close()

    def test_t1_f6_chmod_000_game_dir_non_escalation(self) -> None:
        with fx.make_temp_dir("gsa-t1-000-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game, key, _ = fx.build_steam_game(sandbox)
            game.chmod(0o000)
            try:
                disc = fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sandbox)
                self.assertEqual(disc.returncode, 0, disc.stderr)
                self.assertIn(key, [g["key"] for g in json.loads(disc.stdout)["games"]])
                an = fx.run_cli(self.gsadvisor, ["analyze", key, "--json"], env, sandbox)
                self.assertIn(an.returncode, (3, 4))
                self.assertEqual(game.stat().st_mode & 0o777, 0o000)
            finally:
                game.chmod(0o755)

    def test_t1_f6_path_trap_never_invokes_sudo_pkexec_su(self) -> None:
        with fx.make_temp_dir("gsa-t1-trap-") as tmp:
            sandbox = Path(tmp)
            trap_dir = sandbox / "traps"
            trap_log = fx.install_path_traps(trap_dir)
            env = fx.isolated_env(sandbox, path=str(trap_dir))
            game, key, _ = fx.build_steam_game(sandbox)
            reg = fx.run_cli(
                self.gsadvisor,
                ["register", "trap-game", "--path", str(game)],
                env,
                sandbox,
            )
            self.assertEqual(reg.returncode, 0, reg.stderr)
            for args in (
                ["discover", "--json"],
                ["check", "trap-game", "--json"],
                ["analyze", key, "--json"],
                ["inspect", "trap-game", "--json", "--file", "synthetic.exe"],
                ["snapshot", "save", key, "--json"],
                ["snapshot", "list", key, "--json"],
            ):
                res = fx.run_cli(self.gsadvisor, args, env, sandbox)
                self.assertNotEqual(res.returncode, 99, f"Trap invoked on {args}")
            self.assertFalse(trap_log.exists(), "Privilege escalation trap was invoked")

    def test_t1_f6_target_running_blocks_guarded_allows_offline(self) -> None:
        with fx.make_temp_dir("gsa-t1-run-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game, key, _ = fx.build_steam_game(sandbox)
            fx.run_cli(self.gsadvisor, ["register", "manual-run", "--path", str(game)], env, sandbox)
            sleep_bin = shutil.which("sleep")
            self.assertIsNotNone(sleep_bin)
            target = game / "running-target.exe"
            shutil.copyfile(sleep_bin, target)
            target.chmod(0o700)
            before = fx.outside_xdg_fingerprint(sandbox)
            watch = fx.ReadWatch([game / "synthetic.exe", game / "dxvk.conf"])
            running = subprocess.Popen([str(target), "30"], cwd=game, env={"PATH": ""})
            try:
                disc = fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sandbox)
                self.assertEqual(disc.returncode, 0)
                chk = fx.run_cli(self.gsadvisor, ["check", "manual-run", "--json"], env, sandbox)
                self.assertEqual(chk.returncode, 3)
                slist = fx.run_cli(self.gsadvisor, ["snapshot", "list", "--json"], env, sandbox)
                self.assertEqual(slist.returncode, 0)

                an = fx.run_cli(self.gsadvisor, ["analyze", key, "--json"], env, sandbox)
                an_json = json.loads(an.stdout)
                if an_json["guard"]["reason"] == "host_visibility":
                    self._assert_host_visibility_fail_closed(an, sandbox, None)
                else:
                    self.assertEqual(an.returncode, 4)
                    self.assertEqual(an_json["guard"]["reason"], "target_running")
                    self.assertEqual(an_json["inspection"]["binaries"], [])
                    self.assertEqual(an_json["evidence"]["observations"], [])

                insp = fx.run_cli(
                    self.gsadvisor,
                    ["inspect", "manual-run", "--json", "--file", "synthetic.exe"],
                    env,
                    sandbox,
                )
                insp_json = json.loads(insp.stdout)
                if insp_json["guard"]["reason"] == "host_visibility":
                    self._assert_host_visibility_fail_closed(insp, sandbox, None, is_inspect=True)
                else:
                    self.assertEqual(insp.returncode, 4)
                    self.assertEqual(insp_json["guard"]["reason"], "target_running")
                    self.assertEqual(insp_json["files"], [])

                snap = fx.run_cli(self.gsadvisor, ["snapshot", "save", key, "--json"], env, sandbox)
                snap_json = json.loads(snap.stdout)
                if snap_json["capture"]["report"]["guard"]["reason"] == "host_visibility":
                    self._assert_host_visibility_fail_closed(snap, sandbox, None, is_snapshot=True)
                else:
                    self.assertEqual(snap.returncode, 4)
                    self.assertEqual(snap_json["capture"]["report"]["guard"]["reason"], "target_running")
                    self.assertEqual(snap_json["capture"]["report"]["inspection"]["binaries"], [])
                self.assertEqual(watch.opened_paths(), [])
                self.assertEqual(fx.outside_xdg_fingerprint(sandbox), before)
            finally:
                if running.stdout is not None:
                    running.stdout.close()
                fx.terminate_proc(running)
                watch.close()

    def test_t1_f6_desktop_rejects_cli_flags_and_removed_worker_flag(self) -> None:
        with fx.make_temp_dir("gsa-t1-desk-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            for flag in ("--help", "--version", "discover", "-v"):
                res = fx.run_cli(self.desktop, [flag], env, sandbox)
                self.assertEqual(res.returncode, 2, f"Expected exit 2 for {flag}")
                self.assertIn("Invalid desktop arguments.", res.stderr)
                self.assertEqual(res.stdout, "")
            bad_worker = fx.run_cli(
                self.desktop,
                ["--__inspection-worker-v1", "1", "0"],
                env,
                sandbox,
            )
            self.assertEqual(bad_worker.returncode, 1)
            self.assertEqual(bad_worker.stdout, "")


class TestLifecycleTier2F6(unittest.TestCase):
    """Tier 2: Boundary & adversarial process/guard/XDG lifecycle tests (F6)."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.gsadvisor = fx.resolve_binary("gsadvisor")
        cls.desktop = fx.resolve_binary("gsadvisor-desktop")

    def test_t2_f6_wine_z_drive_target_running_blocks_analyze_and_inspect(self) -> None:
        with fx.make_temp_dir("gsa-t2-wine-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game, key, _ = fx.build_steam_game(sandbox)
            fx.run_cli(self.gsadvisor, ["register", "wine-game", "--path", str(game)], env, sandbox)
            sleep_bin = shutil.which("sleep")
            assert sleep_bin is not None
            wine_arg = "Z:" + str(game / "wine-title.exe").replace("/", "\\")
            watch = fx.ReadWatch([game / "synthetic.exe"])
            running = subprocess.Popen([wine_arg, "30"], executable=sleep_bin, cwd=game, env={"PATH": ""})
            try:
                an = fx.run_cli(self.gsadvisor, ["analyze", key, "--json"], env, sandbox)
                rep = json.loads(an.stdout)
                if rep["guard"]["reason"] == "host_visibility":
                    if fx.require_live_host():
                        self.fail("GSA_REQUIRE_LIVE_HOST=1 forbids host_visibility")
                    self.assertEqual(an.returncode, 4)
                else:
                    self.assertEqual(an.returncode, 4)
                    self.assertEqual(rep["guard"]["reason"], "target_running")
                self.assertEqual(watch.opened_paths(), [])
            finally:
                if running.stdout is not None:
                    running.stdout.close()
                fx.terminate_proc(running)
                watch.close()

    def test_t2_f6_hostile_desktop_lookalike_in_game_dir_blocked(self) -> None:
        with fx.make_temp_dir("gsa-t2-hostile-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game, key, _ = fx.build_steam_game(sandbox)
            sleep_bin = shutil.which("sleep")
            assert sleep_bin is not None
            lookalike = game / "gsadvisor-desktop"
            shutil.copyfile(sleep_bin, lookalike)
            lookalike.chmod(0o700)
            running = subprocess.Popen([str(lookalike), "30"], cwd=game, env={"PATH": ""})
            try:
                res = fx.run_cli(self.gsadvisor, ["analyze", key, "--json"], env, sandbox)
                rep = json.loads(res.stdout)
                if rep["guard"]["reason"] == "host_visibility":
                    if fx.require_live_host():
                        self.fail("GSA_REQUIRE_LIVE_HOST=1 forbids host_visibility")
                    self.assertEqual(res.returncode, 4)
                else:
                    self.assertEqual(res.returncode, 4)
                    self.assertEqual(rep["guard"]["reason"], "target_running")
                self.assertEqual(rep["inspection"]["binaries"], [])
            finally:
                if running.stdout is not None:
                    running.stdout.close()
                fx.terminate_proc(running)

    def _assert_zero_worker_children(self, parent_pid: int, binary: Path) -> None:
        try:
            tasks = list(Path(f"/proc/{parent_pid}/task").iterdir())
        except (FileNotFoundError, ProcessLookupError):
            return
        child_pids: set[int] = set()
        for task in tasks:
            try:
                child_pids.update(int(p) for p in (task / "children").read_bytes().split())
            except (FileNotFoundError, ProcessLookupError):
                continue
        for cpid in child_pids:
            cur = fx.process_identity(cpid)
            if not cur or cur["state"] == b"Z":
                continue
            try:
                cmd = Path(f"/proc/{cpid}/cmdline").read_bytes()
                self.assertNotIn(
                    b"--__inspection-worker-v1",
                    cmd,
                    "Removed inspection worker flag was spawned",
                )
                try:
                    same_exe = Path(f"/proc/{cpid}/exe").samefile(binary)
                except (FileNotFoundError, ProcessLookupError, PermissionError):
                    same_exe = False
                self.assertFalse(
                    same_exe,
                    f"Unexpected self-reexec child spawned for {binary.name}",
                )
            except (FileNotFoundError, ProcessLookupError):
                continue

    def test_t2_f6_inprocess_inspection_spawns_zero_workers_and_bounds_large_pe(self) -> None:
        with fx.make_temp_dir("gsa-t2-inproc-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game, _, _ = fx.build_steam_game(sandbox)
            pe = (fx.ROOT / "tests/fixtures/pe/pe64.bin").read_bytes()
            slow = game / "slow.dll"
            slow.write_bytes(pe)
            with slow.open("ab") as f:
                f.truncate(96 * 1024 * 1024)
            second = game / "second.dll"
            second.write_bytes(pe)
            fx.run_cli(self.gsadvisor, ["register", "inproc-game", "--path", str(game)], env, sandbox)
            before = fx.outside_xdg_fingerprint(sandbox)

            proc = subprocess.Popen(
                [str(self.gsadvisor), "inspect", "inproc-game", "--json", "--file", "slow.dll", "--file", "second.dll"],
                env=env,
                cwd=sandbox,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            try:
                deadline = time.monotonic() + 10.0
                while proc.poll() is None:
                    self.assertLess(time.monotonic(), deadline, "In-process inspect timed out")
                    self._assert_zero_worker_children(proc.pid, self.gsadvisor)
                    time.sleep(0.002)
                out, err = proc.communicate(timeout=5)
                rep = json.loads(out)
                if rep["guard"]["reason"] == "host_visibility":
                    if fx.require_live_host():
                        self.fail("GSA_REQUIRE_LIVE_HOST=1 forbids host_visibility")
                    self.assertEqual(proc.returncode, 4)
                else:
                    self.assertEqual(proc.returncode, 3, err)
                    self.assertEqual(len(rep["files"]), 2)
                    self.assertEqual(rep["files"][1]["evidence"]["format"], "pe32_plus")
                self.assertEqual(fx.outside_xdg_fingerprint(sandbox), before)
            finally:
                fx.terminate_proc(proc)

    def test_t2_f6_desktop_assessment_spawns_zero_gtk_workers(self) -> None:
        bridge = _get_bridge()
        with fx.make_temp_dir("gsa-t2-noworker-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game, key, _ = fx.build_steam_game(sandbox, title="ZeroWorkerDesktopGame", with_xess=True)
            with (game / "libxess.dll").open("ab") as f:
                f.truncate(96 * 1024 * 1024)
            before_steam = fx.fingerprint(sandbox / "data/Steam")
            pid = None
            try:
                pid = bridge.launch(self.desktop, env, sandbox)
                identity = f"ZeroWorkerDesktopGame · Steam (native launcher) · {key}"
                bridge.wait_name(pid, identity)
                bridge.click(pid, identity)
                bridge.wait_name(pid, "Assess")
                bridge.click(pid, "Assess")
                deadline = time.monotonic() + 15.0
                terminal = False
                while time.monotonic() < deadline:
                    self._assert_zero_worker_children(pid, self.desktop)
                    items = bridge.snapshot(pid)
                    names = {it["name"] for it in items}
                    if any(n in names for n in ("Partial result", "Assessment blocked", "Assessment aborted")):
                        terminal = True
                        break
                    time.sleep(0.02)
                self.assertTrue(terminal, "Assessment did not reach a terminal state")
                self._assert_zero_worker_children(pid, self.desktop)
                bridge.click(pid, "Close")
                rc, _, stderr = bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr, forbidden=(str(sandbox),))
                self.assertEqual(fx.fingerprint(sandbox / "data/Steam"), before_steam)
            finally:
                if pid is not None:
                    bridge.close_app(pid)

    def test_t2_f6_non_dumpable_and_relative_cwd_target_detected(self) -> None:
        with fx.make_temp_dir("gsa-t2-nondump-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game, key, _ = fx.build_steam_game(sandbox)
            script = (
                "import ctypes, time; "
                "assert ctypes.CDLL(None).prctl(4, 0, 0, 0, 0) == 0; "
                "print('ready', flush=True); time.sleep(30)"
            )
            running = subprocess.Popen(
                [sys.executable, "-c", script, "relative-game.exe"],
                cwd=game,
                stdout=subprocess.PIPE,
                text=True,
            )
            try:
                assert running.stdout is not None
                self.assertEqual(running.stdout.readline().strip(), "ready")
                res = fx.run_cli(self.gsadvisor, ["analyze", key, "--json"], env, sandbox)
                rep = json.loads(res.stdout)
                if rep["guard"]["reason"] == "host_visibility":
                    if fx.require_live_host():
                        self.fail("GSA_REQUIRE_LIVE_HOST=1 forbids host_visibility")
                    self.assertEqual(res.returncode, 4)
                else:
                    self.assertEqual(res.returncode, 4)
                    self.assertEqual(rep["guard"]["reason"], "target_running")
            finally:
                if running.stdout is not None:
                    running.stdout.close()
                fx.terminate_proc(running)

    def test_t2_f6_corrupt_and_symlinked_xdg_rejected_cleanly(self) -> None:
        with fx.make_temp_dir("gsa-t2-xdg-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            outside = sandbox / "outside-target.json"
            outside.write_text('{"steam-native":"auto"}')
            cfg_app = Path(env["XDG_CONFIG_HOME"]) / "gamesetupadvisor"
            cfg_app.symlink_to(outside)
            res = fx.run_cli(self.gsadvisor, ["integrations", "steam-native", "disabled"], env, sandbox)
            self.assertEqual(res.returncode, 2)
            self.assertEqual(outside.read_text(), '{"steam-native":"auto"}')

            cfg_app.unlink()
            cfg_app.mkdir()
            (cfg_app / "integrations.json").write_text('{"steam-native":"disabled","steam-native":"enabled"}')
            disc = fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sandbox)
            self.assertEqual(disc.returncode, 2)

    def test_t2_f6_desktop_inotify_navigation_zero_open(self) -> None:
        bridge = _get_bridge()
        with fx.make_temp_dir("gsa-t2-deskinotify-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game, key, _ = fx.build_steam_game(sandbox, title="Inotify Desktop Game")
            watch = fx.ReadWatch([game / "synthetic.exe", game / "dxvk.conf"])
            pid = None
            try:
                pid = bridge.launch(self.desktop, env, sandbox)
                identity = f"Inotify Desktop Game · Steam (native launcher) · {key}"
                bridge.wait_name(pid, identity)
                bridge.click(pid, identity)
                bridge.wait_name(pid, "Ready to assess")
                time.sleep(0.25)
                bridge.click(pid, "Library")
                bridge.wait_name(pid, "Search game library")
                bridge.click(pid, "Close")
                rc, _, stderr = bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
                self.assertEqual(watch.opened_paths(), [], "Desktop navigation opened game files")
            finally:
                if pid is not None:
                    bridge.close_app(pid)
                watch.close()


class TestLifecycleTier3(unittest.TestCase):
    """Tier 3: Pairwise F6 + F12 CLI/Snapshot/Desktop safety isolation."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.gsadvisor = fx.resolve_binary("gsadvisor")
        cls.desktop = fx.resolve_binary("gsadvisor-desktop")

    def test_t3_f6_f12_lifecycle_cli_snapshot_and_desktop_isolation(self) -> None:
        bridge = _get_bridge()
        with fx.make_temp_dir("gsa-t3-life-") as tmp:
            sandbox = Path(tmp)
            env = fx.isolated_env(sandbox)
            game, key, _ = fx.build_steam_game(sandbox, title="Tier3 Lifecycle Game")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sandbox, key)
            sleep_bin = shutil.which("sleep")
            assert sleep_bin is not None
            exe = game / "live-game.exe"
            shutil.copyfile(sleep_bin, exe)
            exe.chmod(0o700)
            watch = fx.ReadWatch([game / "synthetic.exe", game / "dxvk.conf"])
            running = subprocess.Popen([str(exe), "30"], cwd=game, env={"PATH": ""})
            pid = None
            try:
                # Offline CLI remains operational while target runs
                self.assertEqual(fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sandbox).returncode, 0)
                self.assertEqual(fx.run_cli(self.gsadvisor, ["snapshot", "list", key, "--json"], env, sandbox).returncode, 0)

                # Desktop Assess must fail closed without reading game files
                pid = bridge.launch(self.desktop, env, sandbox)
                identity = f"Tier3 Lifecycle Game · Steam (native launcher) · {key}"
                bridge.wait_name(pid, identity)
                bridge.click(pid, identity)
                bridge.wait_name(pid, "Assess")
                bridge.click(pid, "Assess")
                items = bridge.wait_name(pid, "Assessment blocked")
                if fx.require_live_host():
                    items = bridge.wait_name(pid, fx.GUARD_RECOVERY["target-running"])
                    names = {it["name"] for it in items}
                    self.assertIn(fx.GUARD_RECOVERY["target-running"], names)
                else:
                    expected_reasons = {
                        fx.GUARD_RECOVERY["host-visibility"],
                        fx.GUARD_RECOVERY["target-running"],
                    }
                    names = {it["name"] for it in items}
                    deadline = time.monotonic() + 5.0
                    while not (names & expected_reasons) and time.monotonic() < deadline:
                        time.sleep(0.05)
                        items = bridge.snapshot(pid)
                        names = {it["name"] for it in items}
                    self.assertTrue(
                        bool(names & expected_reasons),
                        f"Missing guard recovery label in {sorted(names)}",
                    )
                self.assertEqual(watch.opened_paths(), [])
                bridge.click(pid, "Close")
                rc, _, stderr = bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    bridge.close_app(pid)
                fx.terminate_proc(running)
                watch.close()


class TestLifecycleTier4(unittest.TestCase):
    """Tier 4 Scenario 6: Full R4 Safety & Fail-Closed Lifecycle end-to-end."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.gsadvisor = fx.resolve_binary("gsadvisor")
        cls.gamesetupadvisor = fx.resolve_binary("gamesetupadvisor")

    def test_t4_scenario_6_full_r4_safety_fail_closed_lifecycle(self) -> None:
        with fx.make_temp_dir("gsa-t4-s6-") as tmp:
            sandbox = Path(tmp)
            trap_dir = sandbox / "traps"
            trap_log = fx.install_path_traps(trap_dir)
            env = fx.isolated_env(sandbox, path=str(trap_dir))
            game, key, _ = fx.build_steam_game(sandbox, title="Scenario 6 R4 Title", with_dlss=True)
            locked_dir = sandbox / "locked-manual-game"
            locked_dir.mkdir()
            (locked_dir / "secret.exe").write_bytes((fx.ROOT / "tests/fixtures/pe/pe64.bin").read_bytes())
            self.assertEqual(
                fx.run_cli(
                    self.gamesetupadvisor,
                    ["register", "locked-r4", "--path", str(locked_dir), "--env", "PROTON_USE_WINED3D=1"],
                    env,
                    sandbox,
                ).returncode,
                0,
            )
            locked_dir.chmod(0o000)
            sleep_bin = shutil.which("sleep")
            assert sleep_bin is not None
            live_exe = game / "anti-cheat-protected.exe"
            shutil.copyfile(sleep_bin, live_exe)
            live_exe.chmod(0o700)
            before = fx.outside_xdg_fingerprint(sandbox)
            watch = fx.ReadWatch([game / "synthetic.exe", game / "dxvk.conf", game / "nvngx_dlss.dll"])
            running = subprocess.Popen([str(live_exe), "30"], cwd=game, env={"PATH": ""})
            try:
                disc = fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sandbox)
                self.assertEqual(disc.returncode, 0)
                chk = fx.run_cli(self.gamesetupadvisor, ["check", "locked-r4", "--json"], env, sandbox)
                self.assertEqual(chk.returncode, 3)

                an = fx.run_cli(self.gsadvisor, ["analyze", key, "--json"], env, sandbox)
                an_json = json.loads(an.stdout)
                self.assertEqual(an.returncode, 4)
                if an_json["guard"]["reason"] == "host_visibility":
                    if fx.require_live_host():
                        self.fail("GSA_REQUIRE_LIVE_HOST=1 forbids host_visibility")
                else:
                    self.assertEqual(an_json["guard"]["reason"], "target_running")
                self.assertEqual(an_json["inspection"]["binaries"], [])
                self.assertEqual(an_json["evidence"]["observations"], [])

                insp = fx.run_cli(
                    self.gsadvisor,
                    ["inspect", "locked-r4", "--json", "--file", "secret.exe"],
                    env,
                    sandbox,
                )
                insp_json = json.loads(insp.stdout)
                if insp.returncode == 4:
                    self.assertEqual(insp_json["files"], [])
                else:
                    self.assertEqual(insp.returncode, 3, insp.stderr)
                    self.assertEqual(len(insp_json["files"]), 1)
                    self.assertEqual(insp_json["files"][0]["issue"], "unreadable_or_unsafe_path")

                self.assertEqual(watch.opened_paths(), [])
                self.assertFalse(trap_log.exists())
                self.assertEqual(fx.outside_xdg_fingerprint(sandbox), before)
            finally:
                locked_dir.chmod(0o755)
                fx.terminate_proc(running)
                watch.close()


if __name__ == "__main__":
    unittest.main()
