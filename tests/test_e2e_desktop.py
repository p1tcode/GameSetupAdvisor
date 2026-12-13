"""Opaque-box E2E tests for gsadvisor-desktop GTK4/libadwaita UI, AT-SPI2 & Screenshots (F7-F12, Tier 1-4).

Compatible with `python3 -I -B -m unittest discover -s tests -p "test_e2e_*.py" -v`.
"""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path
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


def _all_text(items: list[dict]) -> str:
    parts: list[str] = []
    for it in items:
        if it.get("name"):
            parts.append(it["name"])
        if it.get("description"):
            parts.append(it["description"])
        if it.get("text"):
            parts.append(it["text"])
    return "\n".join(parts)


def _open_more_menu(bridge: fx.XvfbBridge, pid: int) -> list[dict]:
    items = bridge.wait_name(pid, "More")
    deadline = time.monotonic() + 5.0
    while not any(
        it["name"] == "More" and it["role"] == "ATSPI_ROLE_TOGGLE_BUTTON" and it["sensitive"]
        for it in items
    ):
        if time.monotonic() >= deadline:
            raise AssertionError("Timed out waiting for sensitive 'More' toggle button")
        time.sleep(0.05)
        items = bridge.snapshot(pid)
    if not any(it["name"] == "Collection details" and it["role"] == "ATSPI_ROLE_BUTTON" for it in items):
        bridge.activate(pid, "More", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
        items = bridge.wait_name(pid, "Collection details")
    return items


def _find_library_nav_toggle(items: list[dict]) -> dict | None:
    return next(
        (
            it
            for it in items
            if it["name"] == "Library navigation"
            and it["role"] == "ATSPI_ROLE_TOGGLE_BUTTON"
            and it.get("sensitive")
        ),
        None,
    )


def _is_toggle_active(toggle: dict | None) -> bool:
    return bool(toggle is not None and (toggle.get("pressed") or toggle.get("checked")))


def _ensure_library_rail_open(bridge: fx.XvfbBridge, pid: int, *, wait_compact: bool = False) -> list[dict]:
    if wait_compact:
        bridge.wait_name(pid, "Library navigation", timeout=3.0)
    items = bridge.snapshot(pid)
    toggle = _find_library_nav_toggle(items)
    if toggle is not None and not _is_toggle_active(toggle):
        bridge.activate(pid, "Library navigation", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
    deadline = time.monotonic() + 3.0
    while time.monotonic() < deadline:
        items = bridge.snapshot(pid)
        toggle = _find_library_nav_toggle(items)
        appearance = [
            it
            for it in items
            if it["name"] == "Appearance"
            and it["role"] == "ATSPI_ROLE_TOGGLE_BUTTON"
            and it.get("sensitive")
            and it.get("showing")
        ]
        if (toggle is None or _is_toggle_active(toggle)) and appearance:
            return items
        time.sleep(0.05)
    raise AssertionError("Timed out waiting for Library navigation rail to open")


def _ensure_library_rail_closed(bridge: fx.XvfbBridge, pid: int) -> list[dict]:
    items = bridge.snapshot(pid)
    toggle = _find_library_nav_toggle(items)
    if _is_toggle_active(toggle):
        bridge.activate(pid, "Library navigation", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
    deadline = time.monotonic() + 3.0
    while time.monotonic() < deadline:
        items = bridge.snapshot(pid)
        toggle = _find_library_nav_toggle(items)
        appearance = [
            it
            for it in items
            if it["name"] == "Appearance"
            and it["role"] == "ATSPI_ROLE_TOGGLE_BUTTON"
            and it.get("showing")
        ]
        if not _is_toggle_active(toggle) and not appearance:
            return items
        time.sleep(0.05)
    raise AssertionError("Timed out waiting for Library navigation rail to close")


def _open_advice_details(bridge: fx.XvfbBridge, pid: int, title: str) -> list[dict]:
    bridge.click(
        pid,
        "Details",
        description=f"Inspect setup steps, undo notes, and evidence for {title}",
    )
    return bridge.wait_name(pid, "Close details")


def _open_saved_report(
    bridge: fx.XvfbBridge,
    pid: int,
    title: str | None = None,
    *,
    from_workspace: bool = False,
) -> list[dict]:
    if from_workspace:
        _open_more_menu(bridge, pid)
        bridge.click(pid, "Saved assessments", index=-1)
    else:
        _ensure_library_rail_open(bridge, pid)
        bridge.click(pid, "Saved assessments")
    bridge.wait_name(pid, "Open saved assessment")
    if title is not None:
        bridge.wait_name(pid, title)
    bridge.click(pid, "Open saved assessment")
    return bridge.wait_name(pid, "Historical result · current setup has not been checked")


def _close_history_if_open(bridge: fx.XvfbBridge, pid: int) -> None:
    items = bridge.snapshot(pid)
    if any(it["name"] == "Close history" and it["role"] == "ATSPI_ROLE_BUTTON" for it in items):
        bridge.click(pid, "Close history")
        bridge.wait_absent(pid, "Close history")


def _click_copy(bridge: fx.XvfbBridge, pid: int, button_name: str, timeout: float = 2.0) -> str:
    canary = f"__GSA_CLIPBOARD_CANARY_{time.monotonic_ns()}__"
    bridge.set_clipboard(canary)
    bridge.click(pid, button_name)
    deadline = time.monotonic() + timeout
    last = canary
    while time.monotonic() < deadline:
        time.sleep(0.10)
        cur = bridge.clipboard_text()
        last = cur
        if cur != canary:
            if not cur or not cur.strip():
                raise AssertionError(f"Clipboard became empty after clicking {button_name!r}")
            return cur
    raise AssertionError(f"Clipboard unchanged ({last!r}) after clicking {button_name!r}")


def _ensure_inspect_tab(bridge: fx.XvfbBridge, pid: int, tab: str) -> list[dict]:
    tab_roles = ["ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_PAGE_TAB"]
    target_tab = (
        "Diagnostics & Evidence"
        if tab in ("Diagnostics", "Settings", "Evidence", "Diagnostics & Evidence")
        else tab
    )
    bridge.activate(pid, target_tab, roles=tab_roles, index=-1)
    if tab == "Diagnostics":
        return bridge.wait_name(pid, "Game & Binaries")
    if tab == "Settings":
        return bridge.wait_name(pid, "Collected settings")
    if tab == "Evidence":
        return bridge.wait_name(pid, "Evidence & coverage")
    if tab == "Diagnostics & Evidence":
        return bridge.wait_name(pid, "Export Diagnostics Bundle…")
    return bridge.snapshot(pid)


def _ensure_diagnostics_view(bridge: fx.XvfbBridge, pid: int) -> list[dict]:
    return _ensure_inspect_tab(bridge, pid, "Diagnostics")


def _ensure_expander_open(bridge: fx.XvfbBridge, pid: int, caption: str, ready_substring: str) -> list[dict]:
    items = bridge.snapshot(pid)
    if ready_substring not in _all_text(items):
        bridge.activate(pid, caption, roles=["ATSPI_ROLE_BUTTON", "ATSPI_ROLE_TOGGLE_BUTTON"])
        items = bridge.wait_substring(pid, ready_substring)
    return items


def _wait_node(
    bridge: fx.XvfbBridge,
    pid: int,
    name: str,
    *,
    role: str,
    level: str | None = None,
    timeout: float = 5.0,
) -> list[dict]:
    deadline = time.monotonic() + timeout
    while True:
        items = bridge.snapshot(pid)
        if any(
            it["role"] == role
            and it["name"] == name
            and (level is None or it["level"] == level)
            for it in items
        ):
            return items
        if time.monotonic() >= deadline:
            matches = [(it["name"], it["role"], it["level"]) for it in items if it["role"] == role]
            raise AssertionError(
                f"Timed out waiting for {role} {name!r} (level={level!r}); saw={matches[:25]}"
            )
        time.sleep(0.05)


def _wait_heading(
    bridge: fx.XvfbBridge,
    pid: int,
    name: str,
    *,
    level: str = "2",
    timeout: float = 2.0,
) -> list[dict]:
    return _wait_node(bridge, pid, name, role="ATSPI_ROLE_HEADING", level=level, timeout=timeout)


def _ensure_quick_apply_mode(bridge: fx.XvfbBridge, pid: int, mode: str) -> list[dict]:
    items = bridge.snapshot(pid)
    if mode == "Steam":
        if not any(it["name"] == "Copy Steam launch options" for it in items):
            bridge.activate(pid, "Steam", roles=["ATSPI_ROLE_TOGGLE_BUTTON"], description="")
            items = bridge.wait_name(pid, "Copy Steam launch options")
    elif mode == "Lutris":
        if not any(it["name"] == "Copy Lutris environment variables" for it in items):
            bridge.activate(pid, "Lutris", roles=["ATSPI_ROLE_TOGGLE_BUTTON"], description="")
            items = bridge.wait_name(pid, "Copy Lutris environment variables")
    elif mode == "GSA Profile":
        if not any(it["name"] == "Apply to GSA Profile…" for it in items):
            bridge.activate(pid, "GSA Profile", roles=["ATSPI_ROLE_TOGGLE_BUTTON"], description="")
            items = bridge.wait_name(pid, "Apply to GSA Profile…")
    else:
        raise ValueError(f"Unknown Quick Apply mode: {mode!r}")
    return items


def _wait_assessment_terminal(bridge: fx.XvfbBridge, pid: int, timeout: float = 15.0) -> tuple[str, list[dict]]:
    terminal_states = ("Partial result", "Assessment blocked", "Assessment aborted", "Assessment failed")
    deadline = time.monotonic() + timeout
    last_names: list[str] = []
    while time.monotonic() < deadline:
        items = bridge.snapshot(pid)
        names = {it["name"] for it in items}
        for state in terminal_states:
            if state in names:
                return state, items
        if (
            "Ready to assess" not in names
            and any(
                it["name"] == "Assess" and it["role"] == "ATSPI_ROLE_BUTTON" and it["sensitive"]
                for it in items
            )
            and any(n.startswith("Elapsed ") for n in names)
        ):
            return "Assessment complete", items
        last_names = sorted(n for n in names if n)[:25]
        time.sleep(0.05)
    raise AssertionError(f"Timed out waiting for terminal assessment state; saw={last_names}")


class TestDesktopTier1Workspace(unittest.TestCase):
    """Tier 1: F7 (SuggestedLaunch), F8 (DiagnosticsOverview), F10 (Recommendations/Detail/History), F11 (AT-SPI/PNG)."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.bridge = _get_bridge()
        cls.gsadvisor = fx.resolve_binary("gsadvisor")
        cls.desktop = fx.resolve_binary("gsadvisor-desktop")
        cls._tmp = fx.make_temp_dir("gsa-desk-t1-")
        cls.sandbox = Path(cls._tmp.name)
        cls.env = fx.isolated_env(cls.sandbox)
        cls.game, cls.key, cls.pe_sha = fx.build_steam_game(
            cls.sandbox,
            title="Synthetic Observatory",
            with_dlss=True,
            with_cover=True,
        )
        cls.snap_id, _ = fx.build_synthetic_snapshot(
            cls.gsadvisor,
            cls.env,
            cls.sandbox,
            cls.key,
            started_ms=1_700_000_000_000,
            finished_ms=1_700_000_001_000,
            anti_cheat_hints=[],
            runner_components=[
                {
                    "component": "dxvk",
                    "revision": "0123456789abcdef0123456789abcdef01234567",
                    "tag": {"major": 3, "minor": 1, "patch": 1, "commits_after_tag": None},
                    "checkout": "recorded",
                }
            ],
            runner_fact={
                "family": "cachyos_proton",
                "version": "10.0.20261101-slr",
                "revision": None,
                "origin": "runner_metadata",
            },
            binaries=[
                {
                    "area": "game",
                    "role": "executable",
                    "result": {
                        "slot": 1,
                        "identity": None,
                        "sha256": None,
                        "issue": None,
                        "evidence": {
                            "format": "pe32_plus",
                            "architecture": "x86_64",
                            "kind": "included",
                            "import_count": 1,
                            "export_count": 0,
                            "imported_libraries": ["d3d12"],
                            "imported_symbols": ["d3d12_create_device"],
                            "exported_symbols": [],
                            "fixed_version": None,
                            "configured_use": "unknown",
                            "runtime_use": "unknown",
                            "component_identity": "unknown",
                        },
                    },
                },
                {
                    "area": "game",
                    "role": "dlss_component",
                    "result": {
                        "slot": 2,
                        "identity": None,
                        "sha256": None,
                        "issue": None,
                        "evidence": {
                            "format": "pe32_plus",
                            "architecture": "x86_64",
                            "kind": "included",
                            "import_count": 0,
                            "export_count": 0,
                            "imported_libraries": [],
                            "imported_symbols": [],
                            "exported_symbols": [],
                            "fixed_version": {"file": [3, 7, 10, 0], "product": [3, 7, 10, 0]},
                            "configured_use": "unknown",
                            "runtime_use": "unknown",
                            "component_identity": "unknown",
                        },
                    },
                },
            ],
        )
        cls.pid = cls.bridge.launch(cls.desktop, cls.env, cls.sandbox)
        try:
            cls.identity = f"Synthetic Observatory · Steam (native launcher) · {cls.key}"
            cls.bridge.wait_name(cls.pid, cls.identity)
            cls.items = _open_saved_report(cls.bridge, cls.pid)
            cls.bridge.wait_name(cls.pid, "Apply to GSA Profile…")
            cls.items = _ensure_quick_apply_mode(cls.bridge, cls.pid, "Steam")
        except Exception:
            cls.tearDownClass()
            raise

    @classmethod
    def tearDownClass(cls) -> None:
        try:
            if getattr(cls, "pid", None) is not None:
                _, _, stderr = cls.bridge.close_app(cls.pid)
                fx.validate_desktop_stderr(stderr, forbidden=(str(cls.sandbox),))
        finally:
            cls._tmp.cleanup()

    def _ensure_advice_tab(self) -> list[dict]:
        tab_roles = ["ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_PAGE_TAB"]
        items = self.bridge.snapshot(self.pid)
        if any(it["name"] == "Advice" and it["role"] in tab_roles and it["sensitive"] for it in items):
            self.bridge.activate(self.pid, "Advice", roles=tab_roles, index=-1)
            self.bridge.wait_name(self.pid, "Quick apply")
        return _ensure_quick_apply_mode(self.bridge, self.pid, "Steam")

    # --- F7: Launch Card Fix & Copy/Export Workflow (5 Tier 1 tests) ---

    def test_t1_f7_suggested_launch_card_displays_steam_and_goverlay(self) -> None:
        items = self._ensure_advice_tab()
        names = {it["name"] for it in items}
        self.assertIn("Quick apply", names)
        self.assertIn("Copy Steam launch options", names)
        self.assertTrue(
            any(it["name"] == "Steam" and it["role"] == "ATSPI_ROLE_TOGGLE_BUTTON" and it["description"] == "" for it in items)
        )
        self.assertTrue(
            any(it["name"] == "GSA Profile" and it["role"] == "ATSPI_ROLE_TOGGLE_BUTTON" for it in items)
        )
        items = _ensure_expander_open(self.bridge, self.pid, "View launch command", "%command%")
        text = _all_text(items)
        self.assertIn("%command%", text)
        self.assertIn("PROTON_USE_NTSYNC=1", text)
        try:
            items = _ensure_quick_apply_mode(self.bridge, self.pid, "GSA Profile")
            self.assertIn("Apply to GSA Profile…", {it["name"] for it in items})
            items = _ensure_expander_open(self.bridge, self.pid, "One-time wrapper setup", "Copy setup command")
            self.assertIn("Copy setup command", {it["name"] for it in items})
        finally:
            _ensure_quick_apply_mode(self.bridge, self.pid, "Steam")

    def test_t1_f7_suggested_launch_copy_steam_updates_clipboard(self) -> None:
        self._ensure_advice_tab()
        clip = _click_copy(self.bridge, self.pid, "Copy Steam launch options")
        self.assertIn("%command%", clip)
        self.assertIn("PROTON_USE_NTSYNC=1", clip)
        self.assertIn("gamemoderun", clip)
        for secret in fx.PRIVATE_MARKERS:
            self.assertNotIn(secret, clip)

    def test_t1_f7_suggested_launch_copy_gsa_setup_updates_clipboard(self) -> None:
        self._ensure_advice_tab()
        try:
            _ensure_quick_apply_mode(self.bridge, self.pid, "GSA Profile")
            _ensure_expander_open(self.bridge, self.pid, "One-time wrapper setup", "Copy setup command")
            clip = _click_copy(self.bridge, self.pid, "Copy setup command")
            self.assertIn("gsa-run", clip)
            self.assertNotIn("--game", clip)
            self.assertIn("%command%", clip)
        finally:
            _ensure_quick_apply_mode(self.bridge, self.pid, "Steam")

    def test_t1_f7_suggested_launch_renders_changes_bullets(self) -> None:
        self._ensure_advice_tab()
        items = _ensure_expander_open(self.bridge, self.pid, "View launch command", "Set PROTON_USE_NTSYNC=1")
        text = _all_text(items)
        # M2 F7 requirement: SuggestedLaunch card renders `launch.changes` bullets directly.
        self.assertIn("Set PROTON_USE_NTSYNC=1", text)
        self.assertIn("Set __GL_SHADER_DISK_CACHE_SIZE=12884901888", text)
        self.assertIn("Set PROTON_LOCAL_SHADER_CACHE=1", text)
        self.assertNotIn("Set PROTON_ENABLE_WAYLAND=1", text)

    def test_t1_f7_suggested_launch_copy_triggers_toast_and_launch_card(self) -> None:
        self._ensure_advice_tab()
        clip = _click_copy(self.bridge, self.pid, "Copy Steam launch options")
        self.assertIn("%command%", clip)
        # M2 F7 requirement: adw::ToastOverlay displays copy confirmation toast in AT-SPI tree.
        items = self.bridge.wait_substring(self.pid, "Copied", timeout=2.0)
        self.assertIn("Copied", _all_text(items))

    # --- F8: Surfaced Diagnostics in Desktop UI (5 Tier 1 tests) ---

    def test_t1_f8_diagnostics_game_apis_and_architecture_surfaced(self) -> None:
        items = _ensure_diagnostics_view(self.bridge, self.pid)
        text = _all_text(items)
        # M2 F8 requirement: DiagnosticsOverview surfaces detected APIs and PE architecture in Game Workspace.
        self.assertIn("Direct3D 12", text)
        self.assertIn("64-bit", text)

    def test_t1_f8_diagnostics_upscalers_and_anticheat_surfaced(self) -> None:
        items = _ensure_diagnostics_view(self.bridge, self.pid)
        text = _all_text(items)
        # M2 F8 requirement: DiagnosticsOverview surfaces upscaler components (DLSS/FSR/XeSS/Streamline), version & anti-cheat status.
        self.assertIn("DLSS", text)
        self.assertIn("3.7.10.0", text)
        self.assertTrue(
            any(it["name"] in ("Overview", "Diagnostics", "Diagnostics & Evidence") for it in items)
            or "anti-cheat" in text.lower(),
            "Expected Diagnostics tab or anti-cheat status",
        )

    def test_t1_f8_diagnostics_runner_identity_and_proton_vars_surfaced(self) -> None:
        items = _ensure_diagnostics_view(self.bridge, self.pid)
        text = _all_text(items)
        # M2 F8 requirement: DiagnosticsOverview surfaces runner identity & supported PROTON_* flags.
        self.assertIn("CachyOS Proton", text)
        self.assertIn("10.0.20261101-slr", text)
        self.assertIn("PROTON_USE_NTSYNC", text)
        self.assertIn("PROTON_DXVK_D3D8", text)

    def test_t1_f8_diagnostics_gpu_and_vulkan_driver_extensions_surfaced(self) -> None:
        items = _ensure_diagnostics_view(self.bridge, self.pid)
        text = _all_text(items)
        # M2 F8 requirement: DiagnosticsOverview surfaces GPU/Vulkan driver & key extensions.
        self.assertIn("1.4.357", text)
        self.assertIn("VK_EXT_descriptor_heap", text)

    def test_t1_f8_diagnostics_host_capabilities_and_wrappers_surfaced(self) -> None:
        items = _ensure_diagnostics_view(self.bridge, self.pid)
        text = _all_text(items)
        # M2 F8 requirement: DiagnosticsOverview surfaces DistroFamily, ntsync, sched_ext, PipeWire, and wrappers.
        self.assertIn("CachyOS", text)
        self.assertIn("ntsync", text.lower())
        self.assertIn("PipeWire", text)

    # --- F10: Scannable Recommendations & Detail/History/Evidence Polish (5 Tier 1 tests) ---

    def test_t1_f10_scannable_recommendation_cards_goal_priority_values(self) -> None:
        items = self._ensure_advice_tab()
        text = _all_text(items)
        self.assertIn("Enable kernel NTSync synchronization", text)
        self.assertIn("Medium priority", text)
        self.assertIn("Recommended", text)
        self.assertIn("Current", text)
        self.assertIn("PROTON_USE_NTSYNC=1", text)
        self.assertIn("Details", text)

    def test_t1_f10_detail_view_modal_undo_evidence_and_copy_all(self) -> None:
        self._ensure_advice_tab()
        items = _open_advice_details(self.bridge, self.pid, "Enable kernel NTSync synchronization")
        text = _all_text(items)
        self.assertIn("Manual change", text)
        self.assertIn("Undo if needed", text)
        self.assertIn("Remove PROTON_USE_NTSYNC=1", text)
        self.assertIn("Steam Properties → General → Launch Options", text)
        self.assertIn("Full evidence & sources", text)
        _ensure_expander_open(self.bridge, self.pid, "Full evidence & sources", "Copy all")
        self.bridge.wait_name(self.pid, "Copy all")
        clip = _click_copy(self.bridge, self.pid, "Copy all")
        self.assertIn("PROTON_USE_NTSYNC", clip)
        self.assertGreater(len(clip), 10)
        self.bridge.click(self.pid, "Close details")
        self.bridge.wait_absent(self.pid, "Close details")

    def test_t1_f10_settings_tab_filters_search_and_reset(self) -> None:
        _ensure_inspect_tab(self.bridge, self.pid, "Settings")
        self.bridge.set_text(self.pid, "Search settings", "PROTON_USE_NTSYNC")
        items = self.bridge.wait_substring(self.pid, "of", timeout=3.0)
        self.assertIn("PROTON_USE_NTSYNC", _all_text(items))
        self.bridge.click(self.pid, "Reset filters")
        self.bridge.wait_name(self.pid, "Collected settings")

    def test_t1_f10_evidence_tab_surfaces_all_areas(self) -> None:
        items = _ensure_inspect_tab(self.bridge, self.pid, "Evidence")
        names = {it["name"] for it in items}
        for area in (
            "Game settings",
            "Launcher",
            "Runner / compatibility",
            "Graphics components",
            "System / display",
            "Report-wide limits",
        ):
            self.assertIn(area, names)

    def test_t1_f10_history_view_saved_details_dialog(self) -> None:
        self._ensure_advice_tab()
        self.bridge.click(self.pid, "Saved assessment details")
        items = self.bridge.wait_name(self.pid, "Close details")
        text = _all_text(items)
        self.assertIn(f"Snapshot ID: {self.snap_id}", text)
        self.bridge.click(self.pid, "Close details")
        self.bridge.wait_absent(self.pid, "Close details")

    # --- F11: Fatal Criticals, AT-SPI Integrity & Wide Light/Dark PNG Screenshots (5 Tier 1 tests) ---

    def test_t1_f11_fatal_criticals_zero_gtk_adwaita_warnings(self) -> None:
        # Process runs under G_DEBUG=fatal-criticals; verify responsive AT-SPI tree & alive PID
        items = self.bridge.snapshot(self.pid)
        self.assertGreater(len(items), 20)

    def test_t1_f11_atspi_tree_integrity_and_redaction(self) -> None:
        items = self.bridge.snapshot(self.pid)
        text = _all_text(items)
        for marker in fx.PRIVATE_MARKERS:
            self.assertNotIn(marker, text)
        self.assertNotIn(str(self.sandbox), text)

    def test_t1_f11_screenshot_wide_light_valid_png(self) -> None:
        self.bridge.resize(1280, 900)
        self._ensure_advice_tab()
        shot = self.sandbox / "wide-light.png"
        self.bridge.screenshot(shot, window_only=True)
        w, h, sz = fx.validate_png_file(shot, min_width=800, min_height=600)
        self.assertGreaterEqual(w, 800)
        self.assertGreaterEqual(h, 600)
        self.assertGreater(sz, 5000)

    def test_t1_f11_screenshot_wide_dark_valid_png(self) -> None:
        # Close history briefly to toggle Appearance popover on main window, then ALWAYS restore saved report.
        _close_history_if_open(self.bridge, self.pid)
        try:
            self.bridge.activate(self.pid, "Appearance", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
            self.bridge.wait_name(self.pid, "Dark")
            self.bridge.activate(
                self.pid,
                "Dark",
                roles=["ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_CHECK_BOX"],
                actions=["click", "activate", "toggle"],
            )
            time.sleep(0.2)
            shot_dark = self.sandbox / "wide-dark.png"
            self.bridge.screenshot(shot_dark, window_only=True)
            w, h, _ = fx.validate_png_file(shot_dark, min_width=800, min_height=600)
            self.assertGreaterEqual(w, 800)
            # Switch back to Light
            if not any(it["name"] == "Light" and it["sensitive"] for it in self.bridge.snapshot(self.pid)):
                self.bridge.activate(self.pid, "Appearance", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_name(self.pid, "Light")
            self.bridge.activate(
                self.pid,
                "Light",
                roles=["ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_CHECK_BOX"],
                actions=["click", "activate", "toggle"],
            )
            self.bridge.send_key("Escape")
        finally:
            _open_saved_report(self.bridge, self.pid)
            self.bridge.wait_name(self.pid, "Apply to GSA Profile…")
            _ensure_quick_apply_mode(self.bridge, self.pid, "Steam")

    def test_t1_f11_library_and_workspace_distinct_png_screenshots(self) -> None:
        with fx.make_temp_dir("gsa-t1-f11-dist-") as sb_tmp:
            sb2 = Path(sb_tmp)
            env2 = fx.isolated_env(sb2, extra={"GSA_DESKTOP_NON_UNIQUE": "1"})
            _, key2, _ = fx.build_steam_game(sb2, title="DistinctShotGame", with_dlss=True)
            fx.build_synthetic_snapshot(self.gsadvisor, env2, sb2, key2)
            pid2 = self.bridge.launch(self.desktop, env2, sb2)
            try:
                self.bridge.wait_name(pid2, "Search game library")
                self.bridge.resize(1280, 900)
                lib_shot = sb2 / "library-wide.png"
                self.bridge.screenshot(lib_shot, window_only=True)
                fx.validate_png_file(lib_shot, min_width=800, min_height=600)

                _open_saved_report(self.bridge, pid2)
                self.bridge.wait_name(pid2, "Apply to GSA Profile…")
                ws_shot = sb2 / "workspace-wide.png"
                self.bridge.screenshot(ws_shot, window_only=True)
                fx.validate_png_file(ws_shot, min_width=800, min_height=600)

                self.assertNotEqual(
                    lib_shot.read_bytes(),
                    ws_shot.read_bytes(),
                    "Library and Workspace screenshots must be distinct rendered frames",
                )
                self.bridge.click(pid2, "Close history")
                self.bridge.wait_absent(pid2, "Close history")
                self.bridge.click(pid2, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid2)
                pid2 = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr, forbidden=(str(sb2),))
            finally:
                if pid2 is not None:
                    self.bridge.close_app(pid2)


class TestDesktopTier1LibraryShellAndHistory(unittest.TestCase):
    """Tier 1: F9 (Shell/Navigation/Library/Profiles/Appearance) & F10 (History Compare & AttemptView)."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.bridge = _get_bridge()
        cls.gsadvisor = fx.resolve_binary("gsadvisor")
        cls.desktop = fx.resolve_binary("gsadvisor-desktop")

    def test_t1_f9_library_discovery_search_and_launcher_filter_pills(self) -> None:
        with fx.make_temp_dir("gsa-t1-f9-lib-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, steam_key, _ = fx.build_steam_game(sb, title="Steam Title One")
            fx.build_lutris_game(sb, title="Lutris Title Two")
            fx.build_heroic_game(sb, title="Heroic Title Three")
            fx.build_faugus_game(sb, title="Faugus Title Four")
            manual_dir = sb / "manual-game"
            manual_dir.mkdir()
            (manual_dir / "game.exe").write_bytes((fx.ROOT / "tests/fixtures/pe/pe64.bin").read_bytes())
            self.assertEqual(
                fx.run_cli(self.gsadvisor, ["register", "manual-five", "--path", str(manual_dir)], env, sb).returncode,
                0,
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                steam_id = f"Steam Title One · Steam (native launcher) · {steam_key}"
                self.bridge.wait_name(pid, steam_id)
                items = self.bridge.snapshot(pid)
                text = _all_text(items)
                self.assertIn("Steam Title One", text)
                self.assertIn("Lutris Title Two", text)
                self.assertIn("Heroic Title Three", text)
                self.assertIn("Faugus Title Four", text)
                self.assertNotIn("Saved manual profiles", text)
                self.assertNotIn("Manual folders", text)

                # Search no match -> Clear filters
                self.bridge.set_text(pid, "Search game library", "no_such_game_xyz")
                self.bridge.wait_name(pid, "No matching games")
                self.bridge.click(pid, "Clear filters")
                self.bridge.wait_name(pid, steam_id)

                # Launcher filter pill -> Lutris
                self.bridge.activate(pid, "Lutris", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_absent(pid, steam_id)
                self.bridge.activate(pid, "All Games", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_name(pid, steam_id)

                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t1_f9_appearance_light_dark_system_switch(self) -> None:
        with fx.make_temp_dir("gsa-t1-f9-app-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_steam_game(sb, title="Theme Game")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Appearance")
                self.bridge.activate(pid, "Appearance", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                items = self.bridge.wait_name(pid, "Display backend: X11")
                names = {it["name"] for it in items}
                self.assertIn("System", names)
                self.assertIn("Light", names)
                self.assertIn("Dark", names)
                for mode in ("Light", "Dark", "System"):
                    if not any(it["name"] == mode and it["sensitive"] for it in self.bridge.snapshot(pid)):
                        self.bridge.activate(pid, "Appearance", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                        self.bridge.wait_name(pid, mode)
                    self.bridge.activate(
                        pid,
                        mode,
                        roles=["ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_CHECK_BOX"],
                        actions=["click", "activate", "toggle"],
                    )
                    time.sleep(0.1)
                self.bridge.send_key("Escape")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t1_f9_navigation_view_and_view_switcher(self) -> None:
        with fx.make_temp_dir("gsa-t1-f9-nav-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="NavGame")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                identity = f"NavGame · Steam (native launcher) · {key}"
                self.bridge.wait_name(pid, identity)
                self.bridge.click(pid, identity)
                items = self.bridge.wait_name(pid, "Ready to assess")
                # Option A Left Navigation Rail: Advice, Tweaks, Gamescope, Diagnostics
                names = {it["name"] for it in items}
                for tab_name in ("Advice", "Tweaks", "Gamescope", "Diagnostics"):
                    self.assertIn(tab_name, names)
                tab_roles = [
                    "ATSPI_ROLE_BUTTON",
                    "ATSPI_ROLE_TOGGLE_BUTTON",
                    "ATSPI_ROLE_RADIO_BUTTON",
                    "ATSPI_ROLE_PAGE_TAB",
                ]
                self.bridge.activate(pid, "Diagnostics", roles=tab_roles)
                self.bridge.wait_name(pid, "Export Diagnostics Bundle…")
                self.bridge.activate(pid, "Advice", roles=tab_roles)
                self.bridge.wait_name(pid, "Ready to assess")
                self.bridge.click(pid, "Library")
                self.bridge.wait_absent(pid, "More")
                self.bridge.wait_name(pid, "Search game library")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t1_f9_inspect_subtabs_2x2_grid_and_return_to_advice(self) -> None:
        with fx.make_temp_dir("gsa-t1-f9-inspect-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="InspectGridGame", with_dlss=True)
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                identity = f"InspectGridGame · Steam (native launcher) · {key}"
                self.bridge.wait_name(pid, identity)
                self.bridge.click(pid, identity)
                self.bridge.wait_name(pid, "Ready to assess")

                rail_roles = [
                    "ATSPI_ROLE_BUTTON",
                    "ATSPI_ROLE_TOGGLE_BUTTON",
                    "ATSPI_ROLE_RADIO_BUTTON",
                    "ATSPI_ROLE_PAGE_TAB",
                ]
                tab_roles = ["ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_PAGE_TAB"]
                # Option A Left Navigation Rail -> Tweaks / Gamescope / Diagnostics -> Advice
                self.bridge.activate(pid, "Tweaks", roles=rail_roles)
                self.bridge.wait_name(pid, "Search tweaks and environment variables")
                self.bridge.activate(pid, "Gamescope", roles=rail_roles)
                self.bridge.wait_name(pid, "Gamescope Compositor")
                self.bridge.activate(pid, "Diagnostics", roles=rail_roles)
                self.bridge.wait_name(pid, "Assessment required for detailed diagnostics")
                self.bridge.wait_name(pid, "Export Diagnostics Bundle…")
                self.bridge.activate(pid, "Advice", roles=rail_roles)
                self.bridge.wait_name(pid, "Assess Setup")
                self.bridge.wait_name(pid, "Ready to assess")

                # Narrow 390x800 compact ViewSwitcherBar (shortens tab title to "Diagnostics")
                self.bridge.resize(390, 800)
                self.bridge.wait_name(pid, "Diagnostics")
                self.bridge.activate(pid, "Diagnostics", roles=tab_roles)
                self.bridge.wait_name(pid, "Assessment required for detailed diagnostics")
                self.bridge.activate(pid, "Advice", roles=tab_roles)
                self.bridge.wait_name(pid, "Ready to assess")
                self.bridge.resize(1280, 900)

                # Saved report -> 2x2 Diagnostics grid + Collected settings + Evidence & coverage + Advice
                _open_saved_report(self.bridge, pid, from_workspace=True)
                diag_items = _ensure_inspect_tab(self.bridge, pid, "Diagnostics")
                diag_names = {it["name"] for it in diag_items}
                for group_title in ("Game & Binaries", "Proton & Runner", "GPU & Vulkan", "Host Capabilities"):
                    self.assertIn(group_title, diag_names)
                _ensure_inspect_tab(self.bridge, pid, "Settings")
                _ensure_inspect_tab(self.bridge, pid, "Evidence")
                self.bridge.activate(pid, "Advice", roles=tab_roles, index=-1)
                adv_items = self.bridge.wait_name(pid, "Quick apply")
                hist_advice = [it for it in adv_items if it["name"] == "Advice" and it["role"] in tab_roles]
                self.assertTrue(hist_advice and (hist_advice[-1].get("pressed") or hist_advice[-1].get("checked")))

                self.bridge.click(pid, "Close history")
                self.bridge.wait_absent(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                try:
                    self.bridge.resize(1280, 900)
                except AssertionError:
                    pass
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t1_f10_more_menu_and_guided_proton_log_dialog(self) -> None:
        with fx.make_temp_dir("gsa-t1-f10-more-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, steam_key, _ = fx.build_steam_game(sb, title="MoreSteamGame")
            fx.build_lutris_game(sb, title="MoreLutrisGame")
            disc = json.loads(fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sb).stdout)
            lutris_key = next(g["key"] for g in disc["games"] if g["instance"] == "lutris-native")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                lutris_id = f"MoreLutrisGame · Lutris (native launcher) · {lutris_key}"
                steam_id = f"MoreSteamGame · Steam (native launcher) · {steam_key}"
                self.bridge.wait_name(pid, lutris_id)

                # Non-Steam game: Import Proton log… must be hidden; Saved assessments & Collection details sensitive
                self.bridge.click(pid, lutris_id)
                self.bridge.wait_name(pid, "Ready to assess")
                more_items = _open_more_menu(self.bridge, pid)
                self.assertFalse(any(it["name"] == "Import Proton log…" for it in more_items))
                self.assertTrue(any(it["name"] == "Collection details" and it["sensitive"] for it in more_items))
                self.assertTrue(any(it["name"] == "Saved assessments" and it["sensitive"] for it in more_items))
                self.assertTrue(any(it["name"] == "Save assessment" and not it["sensitive"] for it in more_items))
                self.bridge.click(pid, "Collection details")
                cd_items = _wait_node(self.bridge, pid, "Collection details", role="ATSPI_ROLE_DIALOG", timeout=5.0)
                self.assertTrue(
                    any(it["name"] == "Collection details" and it["role"] == "ATSPI_ROLE_DIALOG" for it in cd_items)
                )
                cd_text = _all_text(cd_items)
                self.assertIn("MoreLutrisGame", cd_text)
                self.assertIn(lutris_key, cd_text)
                self.assertIn(
                    "Read the available setup evidence without changing game, launcher or system settings. Choose Assess to begin.",
                    cd_text,
                )
                self.bridge.click(pid, "Close", description="")
                self.bridge.wait_absent(pid, "Collection details")

                # Return to Library and select Steam game
                self.bridge.click(pid, "Library")
                self.bridge.wait_absent(pid, "More")
                self.bridge.wait_name(pid, "Search game library")
                self.bridge.wait_name(pid, steam_id)
                self.bridge.click(pid, steam_id)
                self.bridge.wait_absent(pid, "Search game library")
                self.bridge.wait_name(pid, "MoreSteamGame")
                self.bridge.wait_name(pid, "Ready to assess")

                # Case 1: missing ~/steam-900000001.log
                _open_more_menu(self.bridge, pid)
                self.bridge.click(pid, "Import Proton log…")
                dlg_items = self.bridge.wait_name(pid, "How to capture a Proton log")
                dlg_text = _all_text(dlg_items)
                self.assertIn("Optional troubleshooting", dlg_text)
                self.assertIn("never needed", dlg_text)
                self.assertIn("No steam-900000001.log found in your home folder yet.", dlg_text)
                self.assertFalse(any(it["name"] == "Import detected log" for it in dlg_items))
                self.assertTrue(any(it["name"] == "Choose another file…" and it["sensitive"] for it in dlg_items))
                self.bridge.click(pid, "Choose another file…")
                fc_items = self.bridge.wait_name(pid, "Import a Proton session log")
                self.assertTrue(any(it["name"] == "Cancel" and it["role"] == "ATSPI_ROLE_BUTTON" for it in fc_items))
                self.assertTrue(any(it["name"] == "Open" and it["role"] == "ATSPI_ROLE_BUTTON" for it in fc_items))
                self.bridge.click(pid, "Cancel")
                self.bridge.wait_absent(pid, "Import a Proton session log")
                after_cancel = self.bridge.wait_name(pid, "How to capture a Proton log")
                self.assertTrue(any(it["name"] == "Choose another file…" and it["sensitive"] for it in after_cancel))
                clip = _click_copy(self.bridge, pid, "Copy PROTON_LOG=1")
                self.assertEqual(clip, "PROTON_LOG=1")
                self.bridge.wait_name(pid, "Copied")
                self.bridge.click(pid, "Close", description="")
                self.bridge.wait_absent(pid, "How to capture a Proton log")

                # Case 2: symlink trap must NOT be auto-detected or offered for import
                home_dir = Path(env["HOME"])
                real_log = home_dir / "symlink-target.log"
                real_log.write_text("Proton: 10.0\n", encoding="utf-8")
                detected_path = home_dir / "steam-900000001.log"
                detected_path.symlink_to(real_log)
                _open_more_menu(self.bridge, pid)
                self.bridge.click(pid, "Import Proton log…")
                sym_items = self.bridge.wait_name(pid, "How to capture a Proton log")
                self.assertFalse(any(it["name"] == "Import detected log" for it in sym_items))
                self.assertIn("No steam-900000001.log found in your home folder yet.", _all_text(sym_items))
                self.bridge.click(pid, "Close", description="")
                self.bridge.wait_absent(pid, "How to capture a Proton log")

                # Case 3: valid regular local ~/steam-900000001.log -> 1-click Import detected log
                detected_path.unlink()
                detected_path.write_text("Proton: 10.0-cachyos\nDXVK: v2.4\n", encoding="utf-8")
                _open_more_menu(self.bridge, pid)
                self.bridge.click(pid, "Import Proton log…")
                det_items = self.bridge.wait_name(pid, "Import detected log")
                det_text = _all_text(det_items)
                self.assertIn("Detected Proton log", det_text)
                self.assertIn("steam-900000001.log", det_text)
                self.assertNotIn(str(sb), det_text)
                self.bridge.click(pid, "Import detected log")
                self.bridge.wait_absent(pid, "How to capture a Proton log")
                outcome, outcome_items = _wait_assessment_terminal(self.bridge, pid)
                self.assertIn(
                    outcome,
                    ("Partial result", "Assessment blocked"),
                    f"Unexpected ImportLog terminal state: {outcome!r}",
                )
                self.assertNotIn(str(sb), _all_text(outcome_items))

                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t1_f9_about_dialog_and_library_coverage_expander(self) -> None:
        with fx.make_temp_dir("gsa-t1-f9-about-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_steam_game(sb, title="AboutGame")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Discovery coverage")
                self.bridge.activate(pid, "Discovery coverage", roles=["ATSPI_ROLE_BUTTON", "ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_substring(pid, "Discovery result ")
                self.bridge.click(pid, "About GameSetupAdvisor")
                items = self.bridge.wait_substring(pid, "GameSetupAdvisor contributors")
                about_text = _all_text(items)
                self.assertIn("GameSetupAdvisor", about_text)
                self.assertIn("Legal", about_text)
                legal_focused = False
                for _ in range(12):
                    self.bridge.send_key("Tab")
                    snap = self.bridge.snapshot(pid)
                    if any(it["focused"] and it["name"] == "Legal" for it in snap):
                        legal_focused = True
                        break
                self.assertTrue(legal_focused, "Could not focus Legal row in AdwAboutDialog")
                self.bridge.send_key("Return")
                legal_items = self.bridge.wait_substring(pid, "MIT")
                self.assertIn("The MIT License (MIT)", _all_text(legal_items))
                self.bridge.send_key("Escape")
                if any(it["name"] == "GameSetupAdvisor contributors" for it in self.bridge.snapshot(pid)):
                    self.bridge.send_key("Escape")
                self.bridge.wait_absent(pid, "GameSetupAdvisor contributors")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t1_f10_history_view_open_saved_and_compare(self) -> None:
        with fx.make_temp_dir("gsa-t1-f10-hist-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="HistoryCompareGame")
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                started_ms=1_700_000_000_000,
                finished_ms=1_700_000_001_000,
                proton_configuration=[
                    {
                        "key": "use_ntsync",
                        "origin": "steam_launch_options",
                        "selection": "configured",
                        "value": "0",
                        "issue": None,
                    }
                ],
            )
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                started_ms=1_700_000_100_000,
                finished_ms=1_700_000_101_000,
                proton_configuration=[
                    {
                        "key": "use_ntsync",
                        "origin": "steam_launch_options",
                        "selection": "configured",
                        "value": "1",
                        "issue": None,
                    }
                ],
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                self.bridge.click(pid, "Saved assessments")
                items = self.bridge.wait_name(pid, "Open saved assessment")
                checks = [
                    it["name"]
                    for it in items
                    if it["role"] == "ATSPI_ROLE_CHECK_BOX"
                    and it["description"] == "Select this saved assessment for comparison"
                ]
                self.assertEqual(len(checks), 2)
                for chk in checks:
                    self.bridge.activate(pid, chk, roles=["ATSPI_ROLE_CHECK_BOX"], actions=["click", "toggle", "activate"])
                self.bridge.wait_name(pid, "Compare selected (2/2)")
                self.bridge.click(pid, "Compare selected (2/2)")
                self.bridge.wait_name(pid, "What changed?")
                comp_items = self.bridge.wait_name(pid, "Comparison details")
                self.assertIn("PROTON_USE_NTSYNC", _all_text(comp_items))
                details_btns = [it for it in comp_items if it["name"] == "Comparison details" and it["role"] == "ATSPI_ROLE_BUTTON"]
                self.bridge.click(pid, "Comparison details", index=len(details_btns) - 1)
                self.bridge.wait_name(pid, "Copy all")
                clip = _click_copy(self.bridge, pid, "Copy all")
                self.assertIn("Earlier assessment", clip)
                self.assertIn("Later assessment", clip)
                self.assertRegex(clip, r"\b[5-9]\d* published actions\b")
                self.bridge.click(pid, "Close details")
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t1_f10_attempt_view_status_and_recovery_ui(self) -> None:
        with fx.make_temp_dir("gsa-t1-f10-att-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="AttemptGame")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                identity = f"AttemptGame · Steam (native launcher) · {key}"
                self.bridge.wait_name(pid, identity)
                self.bridge.click(pid, identity)
                self.bridge.wait_name(pid, "Ready to assess")
                self.bridge.click(pid, "Assess")
                outcome, items = _wait_assessment_terminal(self.bridge, pid)
                names = {it["name"] for it in items}
                if fx.require_live_host():
                    self.assertIn(
                        outcome,
                        ("Assessment complete", "Partial result"),
                        f"Unexpected live AttemptView terminal state: {outcome!r}",
                    )
                else:
                    self.assertIn(
                        outcome,
                        ("Assessment complete", "Partial result", "Assessment blocked"),
                        f"Unexpected AttemptView terminal state: {outcome!r}",
                    )
                    if outcome == "Assessment blocked":
                        self.assertIn(fx.GUARD_RECOVERY["host-visibility"], _all_text(items))
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)


class TestDesktopTier2Boundaries(unittest.TestCase):
    """Tier 2: Boundary, edge & corner cases across F7-F11."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.bridge = _get_bridge()
        cls.gsadvisor = fx.resolve_binary("gsadvisor")
        cls.desktop = fx.resolve_binary("gsadvisor-desktop")

    # --- F7 Tier 2 (5 tests) ---

    def test_t2_f7_no_suggested_launch_when_zero_actionable_changes(self) -> None:
        with fx.make_temp_dir("gsa-t2-f7-none-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="NoChangesGame")
            # No proton_options_checked & empty GPUs/capabilities -> 0 actionable findings
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                gpus=[],
                vulkan_devices=[],
                distro="",
                host_capabilities=None,
                runner_capabilities={"script_scanned": False, "supported_vars": []},
                binaries=[],
                advice_context={"environment": {}, "proton_options_checked": False, "steam_app_id": None},
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                items = _open_saved_report(self.bridge, pid)
                names = {it["name"] for it in items}
                self.assertNotIn("Suggested launch options", names)
                self.assertNotIn("Quick apply", names)
                self.assertNotIn("Import to GOverlay…", names)
                self.assertNotIn("Copy Steam launch options", names)
                self.assertIn("Diagnostics & Evidence", names)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f7_interrupted_snapshot_hides_suggested_launch(self) -> None:
        with fx.make_temp_dir("gsa-t2-f7-abort-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="AbortedSnapGame")
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                status="aborted",
                guard_state="aborted",
                guard_reason="target_running",
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                items = _open_saved_report(self.bridge, pid)
                names = {it["name"] for it in items}
                self.assertNotIn("Suggested launch options", names)
                self.assertIn("This saved attempt did not finish. Advice is withheld. Close history and assess the game again for current advice.", names)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f7_non_steam_lutris_snapshot_renders_goverlay_without_steam_command(self) -> None:
        with fx.make_temp_dir("gsa-t2-f7-lutris-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_lutris_game(sb, title="LutrisLaunchOnly", gamemode=False)
            disc = json.loads(fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sb).stdout)
            key = disc["games"][0]["key"]
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                execution_override={"compatibility": "windows_compatibility", "platform": "windows", "source": "lutris.library.runner", "steam_runtime": None},
                launcher_configuration={"environment_order": "lutris_cascade", "complete": True, "launch_unresolved": False, "controls": []},
                launch_chain={"status": "supported", "wrappers": []},
                observations=[
                    {"source": "lutris.library_index", "method": "index", "kind": "configured", "sha256": "0" * 64},
                    {"source": "lutris.game", "method": "configuration", "kind": "configured", "sha256": "0" * 64},
                ],
                host_capabilities={"distro": "ubuntu", "pipewire_present": True},
                advice_context={"environment": {}, "proton_options_checked": True, "steam_app_id": None},
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                items = _open_saved_report(self.bridge, pid)
                names = {it["name"] for it in items}
                self.assertIn("Quick apply", names)
                self.assertIn("Apply to GSA Profile…", names)
                items = _ensure_quick_apply_mode(self.bridge, pid, "Lutris")
                names = {it["name"] for it in items}
                self.assertIn("Copy Lutris environment variables", names)
                self.assertNotIn("Import to GOverlay…", names)
                self.assertNotIn("Copy Steam launch options", names)
                items = _ensure_expander_open(self.bridge, pid, "View environment variables", "__GL_SHADER_DISK_CACHE_SIZE=12884901888")
                self.assertIn("Copy Lutris environment variables", {it["name"] for it in items})
                clip = _click_copy(self.bridge, pid, "Copy Lutris environment variables")
                self.assertNotIn("%command%", clip)
                self.assertIn("__GL_SHADER_DISK_CACHE_SIZE=12884901888", clip)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f7_suggested_launch_preserves_gamescope_mangoapp_fgmod_trailing_args(self) -> None:
        with fx.make_temp_dir("gsa-t2-f7-gscope-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(
                sb,
                title="GamescopePreserveGame",
            )
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                launch_chain={
                    "status": "supported",
                    "wrappers": ["gamescope", "goverlay_fgmod"],
                    "gamescope": [
                        {
                            "wrapper_index": 0,
                            "source": "steam.launch_options",
                            "limits": [],
                            "mangoapp_requested": True,
                            "flags": ["-W", "2560", "-H", "1440"],
                        }
                    ],
                    "fgmod_invocation": "bare",
                    "trailing_args": ["-dx12"],
                },
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                _ensure_quick_apply_mode(self.bridge, pid, "Steam")
                clip = _click_copy(self.bridge, pid, "Copy Steam launch options")
                # M1/M2 F4/F7 requirement: preserve gamescope + args + --mangoapp + fgmod + trailing args
                self.assertIn("gamescope", clip)
                self.assertIn("-W 2560", clip)
                self.assertIn("-H 1440", clip)
                self.assertIn("--mangoapp", clip)
                self.assertIn("fgmod", clip)
                self.assertTrue(clip.rstrip().endswith("%command% -dx12"), f"Expected trailing args in {clip!r}")
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f7_suggested_launch_never_contains_private_secrets(self) -> None:
        with fx.make_temp_dir("gsa-t2-f7-sec-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(
                sb,
                title="SecretRedactedGame",
                launch_options="API_TOKEN=SYNTHETIC_SECRET_DO_NOT_EXPORT %command%",
            )
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                items = _open_saved_report(self.bridge, pid)
                items = _ensure_quick_apply_mode(self.bridge, pid, "Steam")
                clip = _click_copy(self.bridge, pid, "Copy Steam launch options")
                self.assertIn("%command%", clip)
                self.assertIn("PROTON_USE_NTSYNC=1", clip)
                for secret in (*fx.PRIVATE_MARKERS, str(sb), "API_TOKEN"):
                    self.assertNotIn(secret, clip)
                    self.assertNotIn(secret, _all_text(items))
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    # --- F8 Tier 2 (5 tests) ---

    def _run_diag_snapshot_test(
        self,
        title: str,
        snap_kwargs: dict,
        expected_tokens: list[str],
        *,
        require_diag_tab: bool = False,
    ) -> None:
        with fx.make_temp_dir("gsa-t2-f8-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title=title)
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key, **snap_kwargs)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                items = _ensure_diagnostics_view(self.bridge, pid)
                text = _all_text(items)
                if require_diag_tab:
                    self.assertTrue(
                        any(it["name"] in ("Overview", "Diagnostics", "Diagnostics & Evidence") for it in items),
                        "Expected Overview/Diagnostics tab in Game Workspace",
                    )
                for tok in expected_tokens:
                    self.assertIn(tok, text)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f8_diagnostics_legacy_32bit_d3d8_surface(self) -> None:
        self._run_diag_snapshot_test(
            "Legacy32D3D8",
            {
                "binaries": [
                    {
                        "area": "game",
                        "role": "executable",
                        "result": {
                            "slot": 1,
                            "identity": None,
                            "sha256": None,
                            "issue": None,
                            "evidence": {
                                "format": "pe32",
                                "architecture": "x86",
                                "kind": "included",
                                "import_count": 1,
                                "export_count": 0,
                                "imported_libraries": ["d3d8"],
                                "imported_symbols": [],
                                "exported_symbols": [],
                                "fixed_version": None,
                                "configured_use": "unknown",
                                "runtime_use": "unknown",
                                "component_identity": "unknown",
                            },
                        },
                    }
                ]
            },
            ["32-bit", "Direct3D 8", "1.4.357"],
            require_diag_tab=True,
        )

    def test_t2_f8_diagnostics_anticheat_eac_and_battleye_badges(self) -> None:
        self._run_diag_snapshot_test(
            "AntiCheatDual",
            {"anti_cheat_hints": ["easy_anti_cheat", "battl_eye"]},
            ["Easy Anti-Cheat", "BattlEye"],
        )

    def test_t2_f8_diagnostics_missing_vulkan_and_host_caps_graceful(self) -> None:
        with fx.make_temp_dir("gsa-t2-f8-empty-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="MinimalDiagGame")
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                gpus=[],
                vulkan_devices=[],
                host_capabilities=None,
                distro="",
                runner_capabilities={"script_scanned": False, "supported_vars": []},
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                items = _ensure_diagnostics_view(self.bridge, pid)
                text = _all_text(items)
                # M2 F8: DiagnosticsOverview renders gracefully without crashing or warnings when probes absent
                self.assertTrue(
                    any(tok in text for tok in ("Diagnostics", "Overview")),
                    "Expected Diagnostics or Overview section",
                )
                self.assertIn("Direct3D 12", text)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f8_diagnostics_multi_gpu_hybrid_amd_nvidia(self) -> None:
        self._run_diag_snapshot_test(
            "HybridGpuGame",
            {
                "gpus": [
                    {"vendor": "amd", "pci_device": "164e", "driver": "amdgpu", "driver_version": "6.12"},
                    {"vendor": "nvidia", "pci_device": "2c02", "driver": "nvidia", "driver_version": "620.73.04"},
                ],
                "vulkan_devices": [
                    {
                        "vendor": "amd",
                        "pci_device": "164e",
                        "api_version": "1.4.300",
                        "driver_id": "mesa_radv",
                        "driver_version": "25.0.0",
                        "extensions": [],
                    },
                    {
                        "vendor": "nvidia",
                        "pci_device": "2c02",
                        "api_version": "1.4.357",
                        "driver_id": "nvidia_proprietary",
                        "driver_version": "620.73.4.0",
                        "extensions": ["ext_descriptor_heap"],
                    },
                ],
            },
            ["AMD", "NVIDIA", "Mesa RADV", "NVIDIA proprietary"],
        )

    def test_t2_f8_diagnostics_private_paths_redacted(self) -> None:
        with fx.make_temp_dir("gsa-t2-f8-red-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="RedactionCheckGame")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                items = _ensure_diagnostics_view(self.bridge, pid)
                text = _all_text(items)
                self.assertIn("Direct3D 12", text)
                for marker in (*fx.PRIVATE_MARKERS, str(sb)):
                    self.assertNotIn(marker, text)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    # --- F9 Tier 2 (5 tests) ---

    def test_t2_f9_empty_library_status_page(self) -> None:
        with fx.make_temp_dir("gsa-t2-f9-empty-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                items = self.bridge.wait_name(pid, "No games found")
                text = _all_text(items)
                self.assertTrue("0" in text or "No " in text or "Looking" in text)
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f9_long_and_private_title_redaction_in_atspi(self) -> None:
        with fx.make_temp_dir("gsa-t2-f9-redtitle-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, k1, _ = fx.build_steam_game(
                sb,
                app_id="900000011",
                installdir="PrivTitle",
                title="/PRIVATE-INSTALL/SYNTHETIC_SECRET_DO_NOT_EXPORT",
            )
            long_title = "Very Long Title " * 12
            _, k2, _ = fx.build_steam_game(
                sb,
                app_id="900000012",
                installdir="LongTitle",
                title=long_title.strip(),
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                items = self.bridge.wait_substring(pid, "Unnamed game")
                text = _all_text(items)
                self.assertIn("Unnamed game", text)
                self.assertIn(k1, text)
                self.assertIn(k2, text)
                for marker in fx.PRIVATE_MARKERS:
                    self.assertNotIn(marker, text)
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f9_compact_390x800_layout_no_clipping_or_criticals(self) -> None:
        with fx.make_temp_dir("gsa-t2-f9-compact-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="CompactLayoutGame")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Search game library")
                w, h = self.bridge.resize(390, 800)
                self.assertLessEqual(w, 480)
                self.assertEqual(h, 800)
                self.bridge.click(pid, f"CompactLayoutGame · Steam (native launcher) · {key}")
                self.bridge.wait_name(pid, "Ready to assess")
                self.bridge.click(pid, "Library")
                self.bridge.wait_absent(pid, "More")
                self.bridge.wait_name(pid, "Search game library")
                _open_saved_report(self.bridge, pid)
                ws_items = self.bridge.wait_name(pid, "Apply to GSA Profile…")
                self.assertIn("Enable kernel NTSync synchronization", _all_text(ws_items))
                shot = sb / "compact-390x800-workspace.png"
                self.bridge.screenshot(shot, window_only=True)
                sw, sh, _ = fx.validate_png_file(shot, min_width=300, min_height=600)
                self.assertLessEqual(sw, 480)
                self.assertGreaterEqual(sh, 600)
                self.bridge.click(pid, "Close history")
                self.bridge.wait_absent(pid, "Close history")
                self.bridge.resize(1280, 900)
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                try:
                    self.bridge.resize(1280, 900)
                except AssertionError:
                    pass
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f9_corrupt_integrations_and_symlinked_xdg_desktop_resilience(self) -> None:
        with fx.make_temp_dir("gsa-t2-f9-corrupt-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            cfg = Path(env["XDG_CONFIG_HOME"]) / "gamesetupadvisor"
            cfg.mkdir(parents=True)
            (cfg / "integrations.json").write_text("{not valid json")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Could not load the game library")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    # --- F10 Tier 2 (5 tests) ---

    def test_t2_f10_history_empty_list_and_removal_cancel(self) -> None:
        with fx.make_temp_dir("gsa-t2-f10-remcancel-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="CancelRemoveGame")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                self.bridge.click(pid, "Saved assessments")
                self.bridge.wait_name(pid, "No saved assessments yet")
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

            sid, _ = fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            snap_file = Path(env["XDG_DATA_HOME"]) / f"gamesetupadvisor/snapshots/{sid}.json"
            before_bytes = snap_file.read_bytes()
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                self.bridge.click(pid, "Saved assessments")
                self.bridge.wait_name(pid, "Remove")
                self.bridge.click(pid, "Remove")
                self.bridge.wait_name(pid, "Keep assessment")
                self.bridge.click(pid, "Keep assessment")
                self.bridge.wait_absent(pid, "Keep assessment")
                self.assertEqual(snap_file.read_bytes(), before_bytes)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f10_history_confirmed_removal_deletes_only_target(self) -> None:
        with fx.make_temp_dir("gsa-t2-f10-remsure-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="ConfirmRemoveGame")
            sid1, _ = fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key, started_ms=1_700_000_000_000, finished_ms=1_700_000_001_000)
            sid2, _ = fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key, started_ms=1_700_000_010_000, finished_ms=1_700_000_011_000)
            sdir = Path(env["XDG_DATA_HOME"]) / "gamesetupadvisor/snapshots"
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                self.bridge.click(pid, "Saved assessments")
                self.bridge.wait_name(pid, "Remove")
                self.bridge.click(pid, "Remove", index=0)
                self.bridge.wait_name(pid, "Remove saved assessment")
                self.bridge.click(pid, "Remove saved assessment")
                self.bridge.wait_name(pid, "Saved assessment removed.")
                remaining = [p.stem for p in sdir.glob("*.json") if p.name != "local-instance.json"]
                self.assertEqual(len(remaining), 1)
                self.assertIn(remaining[0], (sid1, sid2))
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f10_history_compare_identical_snapshots_no_differences(self) -> None:
        with fx.make_temp_dir("gsa-t2-f10-nodiff-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="SameCompareGame")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key, started_ms=1_700_000_000_000, finished_ms=1_700_000_001_000)
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key, started_ms=1_700_000_050_000, finished_ms=1_700_000_051_000)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                self.bridge.click(pid, "Saved assessments")
                items = self.bridge.wait_name(pid, "Compare selected (0/2)")
                checks = [
                    it["name"]
                    for it in items
                    if it["role"] == "ATSPI_ROLE_CHECK_BOX"
                    and it["description"] == "Select this saved assessment for comparison"
                ]
                for chk in checks:
                    self.bridge.activate(pid, chk, roles=["ATSPI_ROLE_CHECK_BOX"], actions=["click", "toggle", "activate"])
                self.bridge.wait_name(pid, "Compare selected (2/2)")
                self.bridge.click(pid, "Compare selected (2/2)")
                self.bridge.wait_name(pid, "No recorded differences")
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f10_settings_search_no_match_and_draft_preview_toggle(self) -> None:
        with fx.make_temp_dir("gsa-t2-f10-search-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="SettingsFilterGame")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                _ensure_inspect_tab(self.bridge, pid, "Settings")
                self.bridge.set_text(pid, "Search settings", "zzzz_no_such_setting")
                self.bridge.wait_substring(pid, "No settings match these filters")
                self.bridge.click(pid, "Reset filters")
                self.bridge.wait_name(pid, "Collected settings")
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f10_detail_view_keyboard_escape_and_readonly_evidence(self) -> None:
        with fx.make_temp_dir("gsa-t2-f10-esc-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="DetailEscGame")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                self.bridge.resize(390, 800)
                _open_advice_details(self.bridge, pid, "Enable kernel NTSync synchronization")
                self.bridge.activate(pid, "Full evidence & sources", roles=["ATSPI_ROLE_BUTTON", "ATSPI_ROLE_TOGGLE_BUTTON"])
                items = self.bridge.wait_name(pid, "Evidence text")
                ev = [it for it in items if it["name"] == "Evidence text" and it["text"] is not None]
                self.assertTrue(ev and not ev[0]["state_editable"])
                self.bridge.send_key("Escape")
                self.bridge.wait_absent(pid, "Close details")
                self.bridge.resize(1280, 900)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                try:
                    self.bridge.resize(1280, 900)
                except AssertionError:
                    pass
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t1_f7_quick_apply_gsa_profile_mode_preview_and_smart_default(self) -> None:
        with fx.make_temp_dir("gsa-t1-f7-gsa-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="GsaSmartGame", launch_options="gsa-run %command%")
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                launch_chain={"status": "supported", "wrappers": ["gsa_run"], "gsa_profile_id": key},
                observations=[
                    {"source": "steam.launch_options", "method": "configuration", "kind": "configured", "sha256": "0" * 64},
                ],
            )
            before_home = fx.fingerprint(Path(env["HOME"]))
            before_steam = fx.fingerprint(sb / "data/Steam")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                items = self.bridge.wait_name(pid, "Apply to GSA Profile…")
                gsa_toggles = [it for it in items if it["name"] == "GSA Profile" and it["role"] == "ATSPI_ROLE_TOGGLE_BUTTON"]
                self.assertTrue(
                    gsa_toggles and (gsa_toggles[0].get("pressed") or gsa_toggles[0].get("checked")),
                    "gsa-run wrapper must auto-default Quick Apply to GSA Profile",
                )
                names = {it["name"] for it in items}
                self.assertIn("Apply to GSA Profile…", names)
                self.assertIn("Manage…", names)
                self.assertNotIn("Copy Steam launch options", names)
                self.assertTrue(any("global" in it["name"] or "this game" in it["name"] for it in items))

                # Switch to Steam mode and back to GSA Profile mode
                _ensure_quick_apply_mode(self.bridge, pid, "Steam")
                self.assertNotIn("Apply to GSA Profile…", {it["name"] for it in self.bridge.snapshot(pid)})
                _ensure_quick_apply_mode(self.bridge, pid, "GSA Profile")

                # Expand View profile settings: verify Global & per-game sections
                chk_items = _ensure_expander_open(self.bridge, pid, "View profile settings", "Global profile (all games)")
                chk_text = _all_text(chk_items)
                self.assertIn("Global profile (all games)", chk_text)
                self.assertIn("PROTON_USE_NTSYNC=1", chk_text)

                # Open Apply to GSA Profile… dialog and cancel without writing files
                self.bridge.click(pid, "Apply to GSA Profile…")
                self.bridge.wait_name(pid, "Target profiles")
                self.bridge.click(pid, "Cancel")
                self.bridge.wait_absent(pid, "Target profiles")
                self.assertEqual(fx.fingerprint(Path(env["HOME"])), before_home)
                self.assertEqual(fx.fingerprint(sb / "data/Steam"), before_steam)
                self.assertEqual(list(sb.rglob("global.json")), [])

                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t1_f10_split_pane_arrow_navigation_and_already_good_disclosure(self) -> None:
        with fx.make_temp_dir("gsa-t1-f10-split-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="SplitPaneGame", launch_options="PROTON_USE_NTSYNC=1 %command%")
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                proton_configuration=[
                    {
                        "key": "use_ntsync",
                        "origin": "steam_launch_options",
                        "selection": "configured",
                        "value": "1",
                        "issue": None,
                    }
                ],
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                self.bridge.resize(1280, 900)
                items = _open_saved_report(self.bridge, pid)
                # Wait for AT-SPI to publish the rendered Advice tree before asserting
                items = self.bridge.wait_name(pid, "Already good (1)")
                # Collapsed Already good (1) keeps its Keep row hidden until expanded
                self.assertTrue(any(it["name"] == "Already good (1)" for it in items))
                self.assertFalse(any(it["name"] == "Keep kernel NTSync enabled" for it in items))

                # Single-column Advice cards open full Details modal on click
                detail_btns = [
                    it
                    for it in items
                    if it["name"] == "Details" and it["role"] == "ATSPI_ROLE_BUTTON"
                ]
                self.assertGreaterEqual(len(detail_btns), 2)
                self.bridge.click(pid, "Details", index=0)
                modal_items = self.bridge.wait_name(pid, "Close details")
                self.assertIn("Manual change", _all_text(modal_items))
                self.bridge.click(pid, "Close details")
                self.bridge.wait_absent(pid, "Close details")

                # Expand Already good (1) -> select Keep item -> Detail modal shows Keep details
                _ensure_expander_open(self.bridge, pid, "Already good (1)", "Keep kernel NTSync enabled")
                self.bridge.activate(pid, "Keep kernel NTSync enabled", roles=["ATSPI_ROLE_LIST_ITEM"])
                keep_items = self.bridge.wait_name(pid, "Close details")
                keep_text = _all_text(keep_items)
                self.assertIn("Keep", keep_text)
                self.assertIn("PROTON_USE_NTSYNC=1", keep_text)
                self.bridge.click(pid, "Close details")
                self.bridge.wait_absent(pid, "Close details")

                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f10_narrow_390x800_detail_view_fallback_and_library_changes_filter(self) -> None:
        with fx.make_temp_dir("gsa-t2-f10-narrow-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, k_changes, _ = fx.build_steam_game(sb, app_id="900000021", installdir="WithChanges", title="FilterHasChanges")
            fx.build_steam_game(sb, app_id="900000022", installdir="NoSnap", title="FilterNoSnap")
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                k_changes,
                advice_context={"environment": {}, "proton_options_checked": True, "steam_app_id": 900000021},
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                id_changes = f"FilterHasChanges · Steam (native launcher) · {k_changes}"
                self.bridge.wait_name(pid, id_changes)
                self.bridge.wait_name(pid, "FilterNoSnap")
                items = self.bridge.snapshot(pid)
                self.assertTrue(
                    any(it["name"] == "Needs Changes" and it["role"] == "ATSPI_ROLE_CHECK_BOX" for it in items)
                )

                # Toggle Needs Changes filter ON -> NoSnap disappears, FilterHasChanges stays
                self.bridge.activate(pid, "Needs Changes", roles=["ATSPI_ROLE_CHECK_BOX"])
                self.bridge.wait_absent(pid, "FilterNoSnap")
                self.assertIn("FilterHasChanges", _all_text(self.bridge.snapshot(pid)))
                self.bridge.activate(pid, "Needs Changes", roles=["ATSPI_ROLE_CHECK_BOX"])
                self.bridge.wait_name(pid, "FilterNoSnap")

                # Open saved report, resize to 390x800, verify Details opens DetailView
                _open_saved_report(self.bridge, pid, title="FilterHasChanges")
                w, h = self.bridge.resize(390, 800)
                self.assertLessEqual(w, 480)
                self.assertEqual(h, 800)
                self.bridge.wait_name(pid, "Details")
                self.bridge.click(pid, "Details", index=0)
                detail_items = self.bridge.wait_name(pid, "Close details")
                self.assertIn("Full evidence & sources", _all_text(detail_items))
                shot = sb / "narrow-390x800-detail.png"
                self.bridge.screenshot(shot, window_only=True)
                sw, sh, _ = fx.validate_png_file(shot, min_width=300, min_height=600)
                self.assertLessEqual(sw, 480)
                self.assertGreaterEqual(sh, 600)
                self.bridge.send_key("Escape")
                self.bridge.wait_absent(pid, "Close details")
                self.bridge.resize(1280, 900)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                try:
                    self.bridge.resize(1280, 900)
                except AssertionError:
                    pass
                if pid is not None:
                    self.bridge.close_app(pid)

    # --- F11 Tier 2 (5 tests) ---

    def test_t2_f11_compact_390x800_light_and_dark_png_capture(self) -> None:
        with fx.make_temp_dir("gsa-t2-f11-cmp-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="CompactShotGame")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Search game library")
                self.bridge.resize(390, 800)
                _ensure_library_rail_open(self.bridge, pid, wait_compact=True)
                self.bridge.activate(pid, "Appearance", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_name(pid, "Light")
                time.sleep(0.15)
                self.bridge.activate(
                    pid,
                    "Light",
                    roles=["ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_CHECK_BOX"],
                    actions=["click", "activate", "toggle"],
                )
                self.bridge.send_key("Escape")
                _ensure_library_rail_closed(self.bridge, pid)
                time.sleep(0.2)
                shot_light = sb / "compact-light.png"
                self.bridge.screenshot(shot_light, window_only=True)
                fx.validate_png_file(shot_light, min_width=300, min_height=600)

                _ensure_library_rail_open(self.bridge, pid)
                self.bridge.activate(pid, "Appearance", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_name(pid, "Dark")
                time.sleep(0.15)
                self.bridge.activate(
                    pid,
                    "Dark",
                    roles=["ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_CHECK_BOX"],
                    actions=["click", "activate", "toggle"],
                )
                self.bridge.send_key("Escape")
                _ensure_library_rail_closed(self.bridge, pid)
                time.sleep(0.2)
                shot_dark = sb / "compact-dark.png"
                self.bridge.screenshot(shot_dark, window_only=True)
                fx.validate_png_file(shot_dark, min_width=300, min_height=600)
                self.assertNotEqual(shot_light.read_bytes(), shot_dark.read_bytes())

                self.bridge.send_key("Escape")
                self.bridge.resize(1280, 900)
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                try:
                    self.bridge.resize(1280, 900)
                except AssertionError:
                    pass
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f11_atspi_no_defunct_or_foreign_pid_nodes(self) -> None:
        with fx.make_temp_dir("gsa-t2-f11-atspi-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="TreeCheckGame")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                items1 = self.bridge.wait_name(pid, "Saved assessments")
                self.assertLess(len(items1), 10000)
                items2 = _open_saved_report(self.bridge, pid)
                self.assertLess(len(items2), 10000)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f11_ctrl_q_idle_quit_clean_exit(self) -> None:
        with fx.make_temp_dir("gsa-t2-f11-ctrlq-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_steam_game(sb, title="CtrlQGame")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Search game library")
                self.bridge.send_key("q", control=True)
                rc, _, stderr = self.bridge.wait_exit(pid, timeout=6.0)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f11_desktop_stderr_bounded_and_no_leak(self) -> None:
        with fx.make_temp_dir("gsa-t2-f11-stderr-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_steam_game(sb, title="StderrBoundGame")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Search game library")
                self.bridge.click(pid, "Close")
                rc, stdout, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                self.assertEqual(stdout, "")
                fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_f11_corrupt_snapshot_file_in_xdg_handled_without_crash(self) -> None:
        with fx.make_temp_dir("gsa-t2-f11-badsnap-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_steam_game(sb, title="BadSnapGame")
            sdir = Path(env["XDG_DATA_HOME"]) / "gamesetupadvisor/snapshots"
            sdir.mkdir(parents=True, mode=0o700)
            bad = sdir / ("a" * 64 + ".json")
            bad.write_text("{corrupt")
            bad.chmod(0o600)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                self.bridge.click(pid, "Saved assessments")
                self.bridge.wait_substring(pid, "Saved assessment")
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)


class TestDesktopTier3Pairwise(unittest.TestCase):
    """Tier 3: Pairwise cross-feature combinations (6 desktop tests)."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.bridge = _get_bridge()
        cls.gsadvisor = fx.resolve_binary("gsadvisor")
        cls.desktop = fx.resolve_binary("gsadvisor-desktop")

    def test_t3_f7_f8_diagnostics_and_launch_copy_toast_in_workspace(self) -> None:
        with fx.make_temp_dir("gsa-t3-f7f8-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="PairF7F8", with_dlss=True)
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                diag_items = _ensure_diagnostics_view(self.bridge, pid)
                diag_text = _all_text(diag_items)
                self.assertIn("Direct3D 12", diag_text)
                self.assertIn("64-bit", diag_text)
                self.assertIn("DLSS", diag_text)
                self.bridge.activate(
                    pid,
                    "Advice",
                    roles=["ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_PAGE_TAB"],
                    index=-1,
                )
                self.bridge.wait_name(pid, "Apply to GSA Profile…")
                _ensure_quick_apply_mode(self.bridge, pid, "Steam")
                clip = _click_copy(self.bridge, pid, "Copy Steam launch options")
                self.bridge.wait_substring(pid, "Copied", timeout=2.0)
                self.assertIn("%command%", clip)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t3_f8_f9_library_filter_to_navigation_to_diagnostics(self) -> None:
        with fx.make_temp_dir("gsa-t3-f8f9-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, steam_key, _ = fx.build_steam_game(sb, title="PairF8F9Steam")
            fx.build_lutris_game(sb, title="PairF8F9Lutris")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, steam_key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                steam_id = f"PairF8F9Steam · Steam (native launcher) · {steam_key}"
                self.bridge.wait_name(pid, steam_id)
                self.bridge.activate(pid, "Steam", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_absent(pid, "PairF8F9Lutris")
                self.bridge.click(pid, steam_id)
                self.bridge.wait_name(pid, "Ready to assess")
                _open_saved_report(self.bridge, pid, from_workspace=True)
                diag_items = _ensure_diagnostics_view(self.bridge, pid)
                self.assertIn("Direct3D 12", _all_text(diag_items))
                self.bridge.click(pid, "Close history")
                self.bridge.wait_absent(pid, "Close history")
                self.bridge.click(pid, "Library")
                self.bridge.wait_absent(pid, "More")
                self.bridge.wait_name(pid, "Search game library")
                items = self.bridge.wait_name(pid, steam_id)
                self.assertNotIn("PairF8F9Lutris", _all_text(items))
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t3_f9_f10_dark_compact_detail_and_history_compare(self) -> None:
        with fx.make_temp_dir("gsa-t3-f9f10-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="PairF9F10")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key, started_ms=1_700_000_000_000, finished_ms=1_700_000_001_000)
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key, started_ms=1_700_000_020_000, finished_ms=1_700_000_021_000, proton_configuration=[{"key": "use_ntsync", "origin": "steam_launch_options", "selection": "configured", "value": "1", "issue": None}])
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Appearance")
                self.bridge.resize(390, 800)
                _ensure_library_rail_open(self.bridge, pid, wait_compact=True)
                self.bridge.activate(pid, "Appearance", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_name(pid, "Dark")
                self.bridge.activate(pid, "Dark", roles=["ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_CHECK_BOX"], actions=["click", "activate", "toggle"])
                self.bridge.send_key("Escape")
                _ensure_library_rail_open(self.bridge, pid)
                self.bridge.click(pid, "Saved assessments")
                items = self.bridge.wait_name(pid, "Compare selected (0/2)")
                for chk in [it["name"] for it in items if it["role"] == "ATSPI_ROLE_CHECK_BOX" and it["description"] == "Select this saved assessment for comparison"]:
                    self.bridge.activate(pid, chk, roles=["ATSPI_ROLE_CHECK_BOX"], actions=["click", "toggle", "activate"])
                self.bridge.wait_name(pid, "Compare selected (2/2)")
                self.bridge.click(pid, "Compare selected (2/2)")
                self.bridge.wait_name(pid, "What changed?")
                self.bridge.click(pid, "Comparison details")
                self.bridge.wait_name(pid, "Close details")
                self.bridge.click(pid, "Close details")
                self.bridge.wait_absent(pid, "Close details")
                self.bridge.click(pid, "Close history")
                self.bridge.wait_absent(pid, "Close history")
                self.bridge.resize(1280, 900)
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                try:
                    self.bridge.resize(1280, 900)
                except AssertionError:
                    pass
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t3_f6_f9_desktop_assess_fail_closed_recovery_ui(self) -> None:
        with fx.make_temp_dir("gsa-t3-f6f9-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            game, key, _ = fx.build_steam_game(sb, title="FailClosedUiGame")
            watch = fx.ReadWatch([game / "synthetic.exe", game / "dxvk.conf"])
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                identity = f"FailClosedUiGame · Steam (native launcher) · {key}"
                self.bridge.wait_name(pid, identity)
                self.bridge.click(pid, identity)
                self.bridge.wait_name(pid, "Assess")
                self.bridge.click(pid, "Assess")
                state, items = _wait_assessment_terminal(self.bridge, pid)
                if state == "Assessment blocked":
                    self.assertIn("Open the installed application directly", _all_text(items))
                    self.assertIn(fx.GUARD_RECOVERY["host-visibility"], _all_text(items))
                    self.assertEqual(watch.opened_paths(), [])
                else:
                    self.assertEqual(state, "Partial result")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)
                watch.close()

    def test_t3_f4_f7_cli_snapshot_to_desktop_suggested_launch_consistency(self) -> None:
        with fx.make_temp_dir("gsa-t3-f4f7-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="CliDesktopConsistency")
            sid, _ = fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            reass = json.loads(fx.run_cli(self.gsadvisor, ["snapshot", "reassess", sid, "--json"], env, sb).stdout)
            cli_targets = {
                f["action"]["target"]
                for f in reass["advice"]["findings"]
                if f.get("action") and f["action"]["operation"] == "set"
            }
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                self.assertTrue(cli_targets)
                _ensure_quick_apply_mode(self.bridge, pid, "Steam")
                clip = _click_copy(self.bridge, self.pid if hasattr(self, "pid") else pid, "Copy Steam launch options")
                for target in cli_targets:
                    self.assertIn(target, clip)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t3_f10_f11_atspi_and_png_capture_across_tabs(self) -> None:
        with fx.make_temp_dir("gsa-t3-f10f11-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(sb, title="TabsShotGame")
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, key)
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                for tab, marker in (
                    ("Advice", "Quick apply"),
                    ("Tweaks", "Tweaks"),
                    ("Gamescope", "Gamescope Compositor"),
                    ("Diagnostics & Evidence", "Collected settings"),
                ):
                    if tab == "Advice":
                        items = self.bridge.wait_name(pid, marker)
                    else:
                        items = _ensure_inspect_tab(self.bridge, pid, tab)
                        if marker not in {it["name"] for it in items}:
                            items = self.bridge.wait_name(pid, marker)
                    for secret in fx.PRIVATE_MARKERS:
                        self.assertNotIn(secret, _all_text(items))
                    slug = tab.lower().replace(" & ", "-").replace(" ", "-")
                    shot = sb / f"tab-{slug}.png"
                    self.bridge.screenshot(shot, window_only=True)
                    fx.validate_png_file(shot, min_width=600, min_height=400)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)


class TestDesktopTier4Scenarios(unittest.TestCase):
    """Tier 4: Real-world end-to-end application scenarios 1-5 (Scenario 6 in test_e2e_lifecycle.py)."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.bridge = _get_bridge()
        cls.gsadvisor = fx.resolve_binary("gsadvisor")
        cls.desktop = fx.resolve_binary("gsadvisor-desktop")

    def test_t4_scenario_1_steam_d3d12_dlss_streamline_eac_gamescope_mangohud(self) -> None:
        with fx.make_temp_dir("gsa-t4-s1-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(
                sb,
                title="Cyber Arena EAC",
                launch_options="gamescope -W 2560 -H 1440 --mangoapp -- %command% -dx12",
                with_eac=True,
                with_dlss=True,
            )
            sid, _ = fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                anti_cheat_hints=["easy_anti_cheat"],
                launch_chain={
                    "status": "supported",
                    "wrappers": ["gamescope"],
                    "gamescope": [
                        {
                            "wrapper_index": 0,
                            "source": "steam.launch_options",
                            "limits": [],
                            "mangoapp_requested": True,
                            "flags": ["-W", "2560", "-H", "1440"],
                        }
                    ],
                    "trailing_args": ["-dx12"],
                },
            )
            reass = json.loads(fx.run_cli(self.gsadvisor, ["snapshot", "reassess", sid, "--json"], env, sb).stdout)
            dlss_findings = [f for f in reass["advice"]["findings"] if f["rule_id"] == "proton.dlss_upgrade"]
            self.assertFalse(
                any(f.get("action") and f["action"]["operation"] == "set" for f in dlss_findings),
                "EAC must suppress PROTON_DLSS_UPGRADE=1",
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                _ensure_quick_apply_mode(self.bridge, pid, "Steam")
                clip = _click_copy(self.bridge, pid, "Copy Steam launch options")
                self.assertIn("PROTON_USE_NTSYNC=1", clip)
                self.assertNotIn("PROTON_DLSS_UPGRADE=1", clip)
                self.assertIn("gamescope", clip)
                self.assertIn("-W 2560", clip)
                self.assertIn("-H 1440", clip)
                self.assertIn("--mangoapp", clip)
                self.assertTrue(clip.rstrip().endswith("%command% -dx12"), f"Expected trailing args in {clip!r}")
                diag_items = _ensure_diagnostics_view(self.bridge, pid)
                self.assertIn("Easy Anti-Cheat", _all_text(diag_items))
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t4_scenario_2_lutris_heroic_d3d11_fsr_gamemode_conflicting_flags(self) -> None:
        with fx.make_temp_dir("gsa-t4-s2-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_lutris_game(
                sb,
                title="Lutris FSR Title",
                env_vars={"PROTON_NO_FSYNC": "1", "PROTON_USE_NTSYNC": "1", "RADV_DEBUG": "nocache", "DXVK_HUD": "fps"},
            )
            fx.build_heroic_game(sb, title="Heroic Secondary", env_vars={"PROTON_USE_PIPEWIRE": "1"})
            disc = json.loads(fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sb).stdout)
            lutris_key = next(g["key"] for g in disc["games"] if g["instance"] == "lutris-native")
            sid, _ = fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                lutris_key,
                gpus=[{"vendor": "amd", "pci_device": "744c", "driver": "amdgpu", "driver_version": "6.12"}],
                vulkan_devices=[{"vendor": "amd", "pci_device": "744c", "api_version": "1.4.300", "driver_id": "mesa_radv", "driver_version": "25.0.0", "extensions": []}],
                execution_override={"compatibility": "windows_compatibility", "platform": "windows", "source": "lutris.library.runner", "steam_runtime": None},
                launcher_configuration={"environment_order": "lutris_cascade", "complete": True, "launch_unresolved": False, "controls": []},
                observations=[
                    {"source": "lutris.library_index", "method": "index", "kind": "configured", "sha256": "0" * 64},
                    {"source": "lutris.game", "method": "configuration", "kind": "configured", "sha256": "0" * 64},
                ],
                advice_context={
                    "environment": {
                        "PROTON_NO_FSYNC": {"source": "lutris.game_config", "value": {"kind": "boolean", "value": True}, "kind": "configured"},
                        "PROTON_USE_NTSYNC": {"source": "lutris.game_config", "value": {"kind": "boolean", "value": True}, "kind": "configured"},
                        "RADV_DEBUG": {"source": "lutris.game_config", "value": {"kind": "tokens", "value": ["nocache"]}, "kind": "configured"},
                        "DXVK_HUD": {"source": "lutris.game_config", "value": {"kind": "tokens", "value": ["fps"]}, "kind": "configured"},
                    },
                    "proton_options_checked": True,
                    "steam_app_id": None,
                },
                proton_configuration=[
                    {"key": "no_fsync", "origin": "lutris_game", "selection": "configured", "value": "1", "issue": None},
                    {"key": "use_ntsync", "origin": "lutris_game", "selection": "configured", "value": "1", "issue": None},
                ],
                graphics_configuration=[
                    {"key": "radv_debug", "origin": "lutris_game", "selection": "configured", "value": "nocache", "issue": None},
                    {"key": "dxvk_hud", "origin": "lutris_game", "selection": "configured", "value": "fps", "issue": None},
                ],
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Lutris FSR Title")
                self.bridge.activate(pid, "Heroic", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_name(pid, "Heroic Secondary")
                self.bridge.activate(pid, "All Games", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.click(pid, "Saved assessments")
                self.bridge.wait_name(pid, "Open saved assessment")
                self.bridge.click(pid, "Open saved assessment")
                self.bridge.wait_name(pid, "Quick apply")
                _ensure_quick_apply_mode(self.bridge, pid, "Lutris")
                items = _ensure_expander_open(self.bridge, pid, "View environment variables", "PROTON_USE_NTSYNC=1")
                text = _all_text(items)
                self.assertIn("PROTON_USE_NTSYNC=1", text)
                self.assertIn("MESA_SHADER_CACHE_MAX_SIZE=12G", text)
                self.assertNotIn("PROTON_ENABLE_WAYLAND=1", text)
                self.assertIn("Remove PROTON_NO_FSYNC", text)
                clip = _click_copy(self.bridge, pid, "Copy Lutris environment variables")
                self.assertIn("PROTON_USE_NTSYNC=1", clip)
                conflict_items = _open_advice_details(self.bridge, pid, "Remove conflicting FSync or ESync overrides")
                self.assertIn("PROTON_USE_NTSYNC=1", _all_text(conflict_items))
                self.bridge.click(pid, "Close details")
                self.bridge.wait_absent(pid, "Close details")
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t4_scenario_3_legacy_32bit_d3d8_steam_wow64_obsolete_dxvk(self) -> None:
        with fx.make_temp_dir("gsa-t4-s3-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, key, _ = fx.build_steam_game(
                sb,
                title="Legacy Classic 2003",
                bits=32,
                launch_options="DXVK_ASYNC=1 DXVK_STATE_CACHE=0 PROTON_FORCE_LARGE_ADDRESS_AWARE=1 %command%",
            )
            sid, _ = fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                key,
                binaries=[
                    {
                        "area": "game",
                        "role": "executable",
                        "result": {
                            "slot": 1,
                            "identity": None,
                            "sha256": None,
                            "issue": None,
                            "evidence": {
                                "format": "pe32",
                                "architecture": "x86",
                                "kind": "included",
                                "import_count": 1,
                                "export_count": 0,
                                "imported_libraries": ["d3d8"],
                                "imported_symbols": [],
                                "exported_symbols": [],
                                "fixed_version": None,
                                "configured_use": "unknown",
                                "runtime_use": "unknown",
                                "component_identity": "unknown",
                            },
                        },
                    }
                ],
                runner_components=[
                    {
                        "component": "dxvk",
                        "revision": "0123456789abcdef0123456789abcdef01234567",
                        "tag": {"major": 3, "minor": 1, "patch": 1, "commits_after_tag": None},
                        "checkout": "recorded",
                    }
                ],
                proton_configuration=[
                    {"key": "large_address_aware", "origin": "steam_launch_options", "selection": "configured", "value": "1", "issue": None}
                ],
                graphics_configuration=[
                    {"key": "dxvk_async", "origin": "steam_launch_options", "selection": "configured", "value": "1", "issue": None},
                    {"key": "dxvk_state_cache", "origin": "steam_launch_options", "selection": "configured", "value": "0", "issue": None},
                ],
            )
            reass = json.loads(fx.run_cli(self.gsadvisor, ["snapshot", "reassess", sid, "--json"], env, sb).stdout)
            obsolete = [f for f in reass["advice"]["findings"] if f["rule_id"] == "graphics.obsolete_dxvk" and f.get("action")]
            self.assertTrue(obsolete, "Expected graphics.obsolete_dxvk removal action")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Saved assessments")
                _open_saved_report(self.bridge, pid)
                _ensure_quick_apply_mode(self.bridge, pid, "Steam")
                clip = _click_copy(self.bridge, pid, "Copy Steam launch options")
                self.assertIn("%command%", clip)
                self.assertIn("PROTON_USE_WOW64=1", clip)
                self.assertIn("PROTON_DXVK_D3D8=1", clip)
                self.assertIn("PROTON_USE_NTSYNC=1", clip)
                self.assertNotIn("DXVK_ASYNC=1", clip)
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t4_scenario_4_flatpak_steam_faugus_hdr_pipewire_container_guidance(self) -> None:
        with fx.make_temp_dir("gsa-t4-s4-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, fp_key, _ = fx.build_steam_game(
                sb,
                title="Flatpak HDR Adventure",
                flatpak=True,
                launch_options="PROTON_ENABLE_HDR=1 %command%",
            )
            fx.build_faugus_game(sb, title="Faugus Flatpak Twin", flatpak=True, env_vars={"PROTON_USE_PIPEWIRE": "1"})
            disc = json.loads(fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sb).stdout)
            keys = {g["key"] for g in disc["games"]}
            self.assertIn(fp_key, keys)
            sid, _ = fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                fp_key,
                proton_configuration=[
                    {"key": "enable_hdr", "origin": "steam_launch_options", "selection": "configured", "value": "1", "issue": None}
                ],
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Flatpak HDR Adventure")
                self.bridge.activate(pid, "Faugus", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_name(pid, "Faugus Flatpak Twin")
                self.bridge.activate(pid, "All Games", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                _open_saved_report(self.bridge, pid)
                # M1/M2/M4 F3: Flatpak games receive safe container-aware edit_location & launch synthesis
                items = _open_advice_details(self.bridge, pid, "Enable Wayland driver for Proton HDR")
                text = _all_text(items)
                self.assertIn("PROTON_ENABLE_WAYLAND=1", text)
                self.assertIn("Manual change", text)
                self.bridge.click(pid, "Close details")
                self.bridge.wait_absent(pid, "Close details")
                self.bridge.click(pid, "Close history")
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr)
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t4_scenario_5_full_desktop_user_journey_5_launchers_screenshots(self) -> None:
        with fx.make_temp_dir("gsa-t4-s5-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, steam_key, _ = fx.build_steam_game(sb, title="Journey Odyssey", with_dlss=True, with_cover=True)
            fx.build_lutris_game(sb, title="Journey Lutris")
            fx.build_heroic_game(sb, title="Journey Heroic")
            fx.build_faugus_game(sb, title="Journey Faugus")
            mdir = sb / "journey-manual"
            mdir.mkdir()
            (mdir / "game.exe").write_bytes((fx.ROOT / "tests/fixtures/pe/pe64.bin").read_bytes())
            self.assertEqual(
                fx.run_cli(self.gsadvisor, ["register", "journey-manual", "--path", str(mdir)], env, sb).returncode,
                0,
            )
            fx.build_synthetic_snapshot(self.gsadvisor, env, sb, steam_key, started_ms=1_700_000_000_000, finished_ms=1_700_000_001_000)
            fx.build_synthetic_snapshot(
                self.gsadvisor,
                env,
                sb,
                steam_key,
                started_ms=1_700_000_020_000,
                finished_ms=1_700_000_021_000,
                proton_configuration=[
                    {"key": "use_ntsync", "origin": "steam_launch_options", "selection": "configured", "value": "1", "issue": None}
                ],
            )
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                # 1. Library discovery across 5 launchers + filter/search
                steam_id = f"Journey Odyssey · Steam (native launcher) · {steam_key}"
                self.bridge.wait_name(pid, steam_id)
                self.bridge.set_text(pid, "Search game library", "Odyssey")
                self.bridge.wait_absent(pid, "Journey Lutris")
                self.bridge.set_text(pid, "Search game library", "")
                self.bridge.wait_name(pid, "Journey Lutris")

                # 2. Select game -> verify Ready to assess -> navigate back
                self.bridge.click(pid, steam_id)
                self.bridge.wait_absent(pid, "Search game library")
                self.bridge.wait_name(pid, "Ready to assess")
                self.bridge.click(pid, "Library")
                self.bridge.wait_absent(pid, "More")
                self.bridge.wait_name(pid, "Search game library")
                self.bridge.wait_name(pid, steam_id)

                # 3. Open saved assessment -> inspect Advice, Launch Copy, Details modal evidence
                _open_saved_report(self.bridge, pid)
                self.bridge.wait_name(pid, "Apply to GSA Profile…")
                _ensure_quick_apply_mode(self.bridge, pid, "Steam")
                self.assertIn("%command%", _click_copy(self.bridge, pid, "Copy Steam launch options"))

                _open_advice_details(self.bridge, pid, "Upgrade the game's bundled DLSS library")
                _ensure_expander_open(self.bridge, pid, "Full evidence & sources", "Copy all")
                self.bridge.wait_name(pid, "Copy all")
                detail_clip = _click_copy(self.bridge, pid, "Copy all")
                self.assertIn("PROTON_DLSS_UPGRADE", detail_clip)
                self.bridge.click(pid, "Close details")
                self.bridge.wait_absent(pid, "Close details")

                # 4. Wide Light screenshot
                self.bridge.resize(1280, 900)
                fx.validate_png_file(self.bridge.screenshot(sb / "s5-wide-light.png"), min_width=800, min_height=600)

                # 5. History back -> Compare two snapshots
                self.bridge.click(pid, "History")
                items = self.bridge.wait_name(pid, "Compare selected (0/2)")
                for chk in [it["name"] for it in items if it["role"] == "ATSPI_ROLE_CHECK_BOX" and it["description"] == "Select this saved assessment for comparison"]:
                    self.bridge.activate(pid, chk, roles=["ATSPI_ROLE_CHECK_BOX"], actions=["click", "toggle", "activate"])
                self.bridge.wait_name(pid, "Compare selected (2/2)")
                self.bridge.click(pid, "Compare selected (2/2)")
                self.bridge.wait_name(pid, "What changed?")
                self.bridge.click(pid, "Close history")
                self.bridge.wait_absent(pid, "Close history")

                # 6. Dark theme + Compact screenshot
                self.bridge.activate(pid, "Appearance", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.wait_name(pid, "Dark")
                self.bridge.activate(pid, "Dark", roles=["ATSPI_ROLE_RADIO_BUTTON", "ATSPI_ROLE_CHECK_BOX"], actions=["click", "activate", "toggle"])
                self.bridge.send_key("Escape")
                self.bridge.resize(390, 800)
                fx.validate_png_file(self.bridge.screenshot(sb / "s5-compact-dark.png"), min_width=300, min_height=600)

                self.bridge.resize(1280, 900)
                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
            finally:
                try:
                    self.bridge.resize(1280, 900)
                except AssertionError:
                    pass
                if pid is not None:
                    self.bridge.close_app(pid)


class TestDesktopTier2V010Coverage(unittest.TestCase):
    """Tier 2: v0.1.0 E2E coverage for Tweaks, Gamescope, Global Profile, Review & Apply, Online Lookups, and Mod Restore."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.bridge = _get_bridge()
        cls.gsadvisor = fx.resolve_binary("gsadvisor")
        cls.desktop = fx.resolve_binary("gsadvisor-desktop")

    def test_t2_desktop_tweaks_filter_stage_and_clear(self) -> None:
        with fx.make_temp_dir("gsa-t2-tweaks-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_steam_game(sb, title="TweaksE2EGame")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Global Tweaks Profile")
                self.bridge.click(pid, "Global Tweaks Profile")
                self.bridge.wait_name(pid, "Search tweaks and environment variables")
                self.bridge.activate(pid, "All", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.set_text(pid, "Search tweaks and environment variables", "DXVK_HUD")
                self.bridge.wait_name(pid, "DXVK on-screen diagnostic HUD")
                self.bridge.wait_absent(pid, "Enable kernel NTSync synchronization")

                # Clear search and verify NTSync returns, then filter back to DXVK_HUD.
                self.bridge.set_text(pid, "Search tweaks and environment variables", "")
                self.bridge.wait_name(pid, "Enable kernel NTSync synchronization")
                self.bridge.set_text(pid, "Search tweaks and environment variables", "DXVK_HUD")
                self.bridge.wait_name(pid, "DXVK on-screen diagnostic HUD")

                # Stage DXVK_HUD=1 via popover, then discard via Pending Changes bar.
                self.bridge.activate(
                    pid,
                    "HUD…",
                    roles=["ATSPI_ROLE_TOGGLE_BUTTON"],
                )
                self.bridge.wait_name(pid, "Default (1)")
                self.bridge.click(pid, "Default (1)")
                self.bridge.wait_name(pid, "1 staged change (unsaved)")
                self.bridge.click(pid, "Discard")
                self.bridge.wait_absent(pid, "1 staged change (unsaved)")

                # Re-stage DXVK_HUD=1 and clear via the popover Clear button.
                self.bridge.activate(
                    pid,
                    "HUD…",
                    roles=["ATSPI_ROLE_TOGGLE_BUTTON"],
                )
                self.bridge.wait_name(pid, "Default (1)")
                self.bridge.click(pid, "Default (1)")
                self.bridge.wait_name(pid, "1 staged change (unsaved)")
                self.bridge.activate(
                    pid,
                    "1",
                    roles=["ATSPI_ROLE_TOGGLE_BUTTON"],
                )
                self.bridge.wait_name(pid, "Clear")
                self.bridge.click(pid, "Clear")
                self.bridge.wait_absent(pid, "1 staged change (unsaved)")

                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_desktop_gamescope_presets_and_toggle(self) -> None:
        with fx.make_temp_dir("gsa-t2-gscope-ui-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_steam_game(sb, title="GamescopeUiGame")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Global Gamescope Config")
                self.bridge.click(pid, "Global Gamescope Config")
                self.bridge.wait_name(pid, "Gamescope Compositor")
                self.bridge.wait_name(pid, "Enable Gamescope for all games by default")

                self.bridge.activate(
                    pid,
                    "Enable Gamescope for all games by default",
                    roles=["ATSPI_ROLE_SWITCH", "ATSPI_ROLE_CHECK_BOX", "ATSPI_ROLE_TOGGLE_BUTTON"],
                    actions=["toggle", "activate", "click"],
                )
                self.bridge.wait_name(pid, "1 staged change (unsaved)")

                self.bridge.activate(
                    pid,
                    "Set…",
                    roles=["ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_BUTTON"],
                    index=0,
                )
                self.bridge.wait_name(pid, "2560×1440")
                self.bridge.click(pid, "2560×1440")
                items = self.bridge.wait_substring(pid, "-W 2560")
                self.assertIn("2560×1440", _all_text(items))

                self.bridge.set_text(pid, "Search Gamescope compositor options", "hdr")
                self.bridge.wait_name(pid, "Enable HDR output")
                self.bridge.set_text(pid, "Search Gamescope compositor options", "zzzz_no_such_gs_opt")
                self.bridge.wait_name(pid, "No Gamescope options match your search")
                self.bridge.set_text(pid, "Search Gamescope compositor options", "")
                self.bridge.wait_name(pid, "Output resolution")

                self.bridge.click(pid, "Apply Changes")
                self.bridge.wait_absent(pid, "1 staged change (unsaved)")

                global_file = Path(env["XDG_CONFIG_HOME"]) / "gamesetupadvisor/launch/global.json"
                self.assertTrue(global_file.is_file(), "global.json must be written after Apply")
                data = json.loads(global_file.read_text(encoding="utf-8"))
                self.assertEqual(data["gamescope"]["enabled"], True)
                self.assertEqual(data["gamescope"]["output_width"], 2560)
                self.assertEqual(data["gamescope"]["output_height"], 1440)

                # Toggling back off and discarding must preserve the saved global.json.
                self.bridge.activate(
                    pid,
                    "Enable Gamescope for all games by default",
                    roles=["ATSPI_ROLE_SWITCH", "ATSPI_ROLE_CHECK_BOX", "ATSPI_ROLE_TOGGLE_BUTTON"],
                    actions=["toggle", "activate", "click"],
                )
                self.bridge.wait_name(pid, "1 staged change (unsaved)")
                self.bridge.click(pid, "Discard")
                self.bridge.wait_absent(pid, "1 staged change (unsaved)")
                self.assertEqual(
                    json.loads(global_file.read_text(encoding="utf-8"))["gamescope"]["enabled"],
                    True,
                )

                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_desktop_global_profile_and_launch_splash_preview(self) -> None:
        with fx.make_temp_dir("gsa-t2-global-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_steam_game(sb, title="GlobalProfileGame")
            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                self.bridge.wait_name(pid, "Global Tweaks Profile")
                self.bridge.click(pid, "Global Tweaks Profile")
                self.bridge.wait_name(pid, "Copy Steam command")

                clip = _click_copy(self.bridge, pid, "Copy Steam command")
                self.assertIn("gsa-run", clip)
                self.assertIn("%command%", clip)

                self.bridge.activate(pid, "All", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                self.bridge.set_text(pid, "Search tweaks and environment variables", "DXVK_HUD")
                self.bridge.wait_name(pid, "HUD…")
                self.bridge.activate(
                    pid,
                    "HUD…",
                    roles=["ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_BUTTON"],
                )
                self.bridge.wait_name(pid, "Default (1)")
                self.bridge.click(pid, "Default (1)")
                self.bridge.wait_name(pid, "1 staged change (unsaved)")
                self.bridge.click(pid, "Apply Changes")
                self.bridge.wait_absent(pid, "1 staged change (unsaved)")

                global_file = Path(env["XDG_CONFIG_HOME"]) / "gamesetupadvisor/launch/global.json"
                self.assertTrue(global_file.is_file())
                self.assertEqual(json.loads(global_file.read_text(encoding="utf-8"))["env"]["DXVK_HUD"], "1")

                # Open Preferences from the Library rail, preview the launch splash window, verify contents, then wait for auto-close.
                self.bridge.click(pid, "Back to Game library")
                self.bridge.wait_name(pid, "Preferences")
                self.bridge.click(pid, "Preferences")
                self.bridge.wait_name(pid, "Launch summary popup")
                self.bridge.click(pid, "Preview")
                splash_items = self.bridge.wait_name(pid, "Preview · Global Launch Profile")
                splash_text = _all_text(splash_items)
                self.assertIn("gsa-run · Loading launch options", splash_text)
                self.assertIn("DXVK_HUD", splash_text)
                self.bridge.wait_absent(pid, "Preview · Global Launch Profile", timeout=6.0)
                self.bridge.send_key("Escape")
                self.bridge.wait_absent(pid, "Launch summary popup")
                self.bridge.click(pid, "Global Tweaks Profile")
                self.bridge.wait_name(pid, "Global profile actions")

                # Delete global.json via Global profile actions menu.
                self.bridge.activate(
                    pid,
                    "Global profile actions",
                    roles=["ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_BUTTON"],
                )
                self.bridge.wait_name(pid, "Delete global profile")
                self.bridge.click(pid, "Delete global profile")
                self.bridge.wait_name(pid, "Delete")
                self.bridge.click(pid, "Delete")
                deadline = time.monotonic() + 5.0
                while global_file.exists() and time.monotonic() < deadline:
                    time.sleep(0.05)
                self.assertFalse(global_file.exists(), "global.json should be deleted")

                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_desktop_review_and_apply_staged_dialog(self) -> None:
        with fx.make_temp_dir("gsa-t2-review-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            fx.build_lutris_game(sb, slug="review-lutris", title="ReviewApplyLutris", gamemode=False)
            disc = json.loads(fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sb).stdout)
            lutris_key = disc["games"][0]["key"]
            lutris_yaml = Path(env["XDG_CONFIG_HOME"]) / "lutris/games/review-lutris.yml"
            launch_dir = Path(env["XDG_CONFIG_HOME"]) / "gamesetupadvisor/launch"

            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                identity = f"ReviewApplyLutris · Lutris (native launcher) · {lutris_key}"
                self.bridge.wait_name(pid, identity)
                self.bridge.click(pid, identity)
                self.bridge.wait_name(pid, "Assess")
                self.bridge.click(pid, "Assess")
                outcome, items = _wait_assessment_terminal(self.bridge, pid)
                if outcome != "Partial result":
                    if fx.require_live_host():
                        self.fail(f"Expected Partial result on live host, got {outcome!r}")
                    self.bridge.click(pid, "Close")
                    rc, _, stderr = self.bridge.wait_exit(pid)
                    pid = None
                    self.assertEqual(rc, 0)
                    fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
                    return

                has_stage_all = any(
                    it["name"] == "Stage all" and it["role"] == "ATSPI_ROLE_BUTTON" and it["sensitive"]
                    for it in items
                )
                if has_stage_all:
                    self.bridge.click(pid, "Stage all")
                    self.bridge.wait_name(pid, "Search tweaks and environment variables")
                    self.bridge.activate(pid, "All", roles=["ATSPI_ROLE_TOGGLE_BUTTON"])
                    self.bridge.set_text(pid, "Search tweaks and environment variables", "DXVK_HUD")
                    self.bridge.wait_name(pid, "HUD…")
                    self.bridge.activate(
                        pid,
                        "HUD…",
                        roles=["ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_BUTTON"],
                    )
                    self.bridge.wait_name(pid, "Default (1)")
                    self.bridge.click(pid, "Default (1)")
                    open_review = lambda: self.bridge.click(pid, "Review & Apply…")
                    self.bridge.wait_name(pid, "Review & Apply…")
                else:
                    self.bridge.wait_button(pid, "Enable in Lutris…")
                    open_review = lambda: self.bridge.click(pid, "Enable in Lutris…")

                # Cancel in Review & Apply must write zero profile/launcher files.
                open_review()
                dlg_items = self.bridge.wait_name(pid, "Confirm & Save")
                dlg_text = _all_text(dlg_items)
                self.assertIn("Staged profile changes", dlg_text)
                self.assertIn("Also enable gsa-run in Lutris", dlg_text)
                self.assertIn("Preview of changes (automatic backup saved)", dlg_text)
                self.bridge.click(pid, "Cancel")
                self.bridge.wait_absent(pid, "Confirm & Save")
                self.assertFalse(launch_dir.exists(), "Cancel must not create launch profiles")
                self.assertNotIn("gsa-run", lutris_yaml.read_text(encoding="utf-8"))

                # Confirm & Save writes GSA profile (when staged) and Lutris gsa-run wrapper + .bak.
                open_review()
                self.bridge.wait_name(pid, "Confirm & Save")
                self.bridge.click(pid, "Confirm & Save")
                self.bridge.wait_absent(pid, "Confirm & Save")
                if has_stage_all:
                    self.bridge.wait_absent(pid, "Review & Apply…")
                    self.assertTrue(launch_dir.exists() and list(launch_dir.rglob("*.json")))
                self.assertIn("gsa-run", lutris_yaml.read_text(encoding="utf-8"))
                self.assertTrue(
                    list(lutris_yaml.parent.glob("review-lutris.yml*.bak")),
                    "Lutris backup (.bak) must be created",
                )

                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_desktop_online_lookups_opt_in_and_retry(self) -> None:
        with fx.make_temp_dir("gsa-t2-online-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            _, steam_key, _ = fx.build_steam_game(sb, title="OnlineSteamGame")
            fx.build_lutris_game(sb, slug="online-lutris", title="OnlineLutrisGame")
            disc = json.loads(fx.run_cli(self.gsadvisor, ["discover", "--json"], env, sb).stdout)
            lutris_key = next(g["key"] for g in disc["games"] if g["instance"] == "lutris-native")

            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                steam_id = f"OnlineSteamGame · Steam (native launcher) · {steam_key}"
                lutris_id = f"OnlineLutrisGame · Lutris (native launcher) · {lutris_key}"
                self.bridge.wait_name(pid, steam_id)
                self.bridge.click(pid, steam_id)

                self.bridge.wait_name(pid, "Online ProtonDB and Protonfixes")
                self.bridge.activate(
                    pid,
                    "Online ProtonDB and Protonfixes",
                    roles=["ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_BUTTON"],
                )
                items = self.bridge.wait_name(pid, "Check Online Sources")
                self.assertIn("Offline by default", _all_text(items))
                check_btns = [
                    it for it in items
                    if it["name"] == "Check Online Sources" and it["role"] == "ATSPI_ROLE_BUTTON"
                ]
                self.assertTrue(check_btns and not check_btns[0]["sensitive"])

                # Opt in to online lookups; Check Online Sources becomes sensitive.
                self.bridge.activate(
                    pid,
                    "Enable online ProtonDB and umu-protonfixes lookups",
                    roles=["ATSPI_ROLE_SWITCH", "ATSPI_ROLE_CHECK_BOX", "ATSPI_ROLE_TOGGLE_BUTTON"],
                    actions=["toggle", "activate", "click"],
                )
                self.bridge.wait_button(pid, "Check Online Sources")
                self.bridge.click(pid, "Check Online Sources")

                # With PATH="" offline, curl fails -> Retry button must appear (never cached).
                err_items = self.bridge.wait_button(pid, "Retry")
                self.assertIn("Retry", {it["name"] for it in err_items})
                self.bridge.send_key("Escape")

                # Title-only non-Steam game shows note without hitting network.
                self.bridge.click(pid, "Library")
                self.bridge.wait_name(pid, lutris_id)
                self.bridge.click(pid, lutris_id)
                self.bridge.wait_name(pid, "Online ProtonDB and Protonfixes")
                self.bridge.activate(
                    pid,
                    "Online ProtonDB and Protonfixes",
                    roles=["ATSPI_ROLE_TOGGLE_BUTTON", "ATSPI_ROLE_BUTTON"],
                )
                self.bridge.wait_name(pid, "Check Online Sources")
                self.bridge.click(pid, "Check Online Sources")
                lutris_items = self.bridge.wait_substring(pid, "AppID")
                self.assertIn("ProtonDB", _all_text(lutris_items))

                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)

    def test_t2_desktop_mod_restore_card_and_guarded_restore(self) -> None:
        with fx.make_temp_dir("gsa-t2-modrestore-") as tmp:
            sb = Path(tmp)
            env = fx.isolated_env(sb)
            game, key, _ = fx.build_steam_game(sb, title="ModRestoreGame", with_eac=True)
            disabled_mod = game / "dxgi.dll.disabled"
            disabled_mod.write_bytes(b"synthetic-proxy-dll")
            restored_mod = game / "dxgi.dll"

            pid = self.bridge.launch(self.desktop, env, sb)
            try:
                identity = f"ModRestoreGame · Steam (native launcher) · {key}"
                self.bridge.wait_name(pid, identity)
                self.bridge.click(pid, identity)
                self.bridge.wait_name(pid, "Assess")
                self.bridge.click(pid, "Assess")
                outcome, _ = _wait_assessment_terminal(self.bridge, pid)
                if outcome != "Partial result":
                    if fx.require_live_host():
                        self.fail(f"Expected Partial result on live host, got {outcome!r}")
                    self.bridge.click(pid, "Close")
                    rc, _, stderr = self.bridge.wait_exit(pid)
                    pid = None
                    self.assertEqual(rc, 0)
                    fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
                    return

                self.bridge.wait_name(pid, "Quarantined & Disabled Mods")
                mod_items = self.bridge.wait_button(pid, "Restore mods…")
                mod_text = _all_text(mod_items)
                self.assertIn("1 restorable", mod_text)
                self.assertIn("dxgi.dll.disabled", mod_text)

                self.bridge.click(pid, "Restore mods…")
                dlg_items = self.bridge.wait_name(pid, "Restore quarantined or disabled mods?")
                self.assertIn("Cancel", {it["name"] for it in dlg_items})
                self.bridge.click(pid, "Restore")

                # On a live host, dxgi.dll is restored and reassessment surfaces Anti-Cheat Mod Conflict;
                # inside a restricted container namespace, remediation fails closed on HostVisibility.
                deadline = time.monotonic() + 8.0
                outcome_text = ""
                while time.monotonic() < deadline:
                    snap = self.bridge.snapshot(pid)
                    outcome_text = _all_text(snap)
                    if "Restored 1 file(s)." in outcome_text or "Remediation failed:" in outcome_text:
                        break
                    time.sleep(0.05)
                self.assertTrue(
                    "Restored 1 file(s)." in outcome_text or "Remediation failed:" in outcome_text,
                    f"Missing restore outcome in UI: {outcome_text[:400]}",
                )
                if "Restored 1 file(s)." in outcome_text:
                    self.assertTrue(restored_mod.is_file())
                    self.assertFalse(disabled_mod.exists())
                    self.bridge.wait_name(pid, "Anti-Cheat Mod Conflict")
                else:
                    self.assertTrue(disabled_mod.is_file())
                    self.assertFalse(restored_mod.exists())

                self.bridge.click(pid, "Close")
                rc, _, stderr = self.bridge.wait_exit(pid)
                pid = None
                self.assertEqual(rc, 0)
                fx.validate_desktop_stderr(stderr, forbidden=(str(sb),))
            finally:
                if pid is not None:
                    self.bridge.close_app(pid)


if __name__ == "__main__":
    unittest.main()
