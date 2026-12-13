---
name: gtk4-arch-ubuntu-ci
description: >-
  Guide for writing, testing, and debugging GTK4/libadwaita desktop tests and
  GitHub Actions CI when developing on rolling-release Arch/CachyOS (newer GTK,
  libadwaita, at-spi2-core, Wayland) while CI runs on Ubuntu 24.04 LTS (GTK 4.14,
  libadwaita 1.5, at-spi2-core 2.52, WM-less Xvfb). Use whenever adding or
  modifying desktop widget tests, AT-SPI2 E2E tests, Xvfb harnesses, or
  .github/workflows/ CI jobs, or when a desktop test passes locally on Arch but
  fails on GitHub Actions.
---

# GTK4 Arch-vs-Ubuntu 24.04 CI Compatibility Skill

Use this runbook to prevent and rapidly diagnose discrepancies between a local
Arch/CachyOS Wayland workstation and GitHub Actions `ubuntu-24.04` runners.

## 1. Environment Delta at a Glance

| Layer | Local Arch / CachyOS | GitHub Actions `ubuntu-24.04` |
| --- | --- | --- |
| GTK4 | 4.18–4.20+ | **4.14.2** |
| libadwaita | 1.7–1.8+ | **1.5.0** |
| `at-spi2-core` | 2.56+ (`ATSPI_ROLE_BUTTON`) | **2.52** (`ATSPI_ROLE_PUSH_BUTTON`) |
| Display / WM | Wayland compositor (KDE/GNOME) | **WM-less Xvfb** (X11, no compositor) |
| Renderer | Hardware GPU (Vulkan/GL) | **Software Cairo** (`GSK_RENDERER=cairo`) |
| Host probes | Tuned sysctls, real GPU, CachyOS tools | Stock sysctls (`vm.max_map_count=262144`, `split_lock_mitigate=1`), `llvmpipe`, no `game-performance` |

---

## 2. Rules for Rust GTK4 / libadwaita Widget Tests

Follow these rules whenever writing or updating `#[ignore]` GTK tests in `crates/gsa-desktop`:

1. **Always `settle()` after `until(|| dialog.is_mapped())` before closing:**
   - **Why:** `libadwaita 1.5.0` has a race where calling `dialog.close()` or clicking an `adw::AlertDialog` response button on the same tick `is_mapped()` turns `true` drops the close transition—`closed` never fires and `is_mapped()` stays `true` until timeout.
   - **Pattern:**
     ```rust
     dialog.present(Some(&window));
     until(|| dialog.is_mapped());
     settle();
     // Now safe to click a response button or call dialog.close()
     ```
2. **Wait for the previous `adw::AlertDialog` to unmap before presenting another:**
   - When opening two alerts sequentially on the same `adw::Window`, wait for `!first.is_mapped()` and match the second alert by `d.heading()` rather than grabbing the first mapped `adw::AlertDialog`.
3. **Disable animations in headless GTK test initialization:**
   - Right after `adw::init()`, call `gtk::Settings::default().set_gtk_enable_animations(false)`.
4. **Never assert exact `default_size() == (w, h)` when resizing:**
   - GTK 4.14 can clamp `default_size().0` to a slightly larger minimum (e.g., `396` for requested `390`) while the actual allocated surface is within tolerance (`386x790`). Assert tolerance (`<= 20px`) on both `default_size()` and actual `width()`/`height()`.
5. **Avoid `is_visible()` on buttons inside popovers of offscreen scrolled `MenuButton`s:**
   - Under GTK 4.14 Xvfb, popovers anchored to offscreen widgets inside a `ScrolledWindow` may leave `is_visible() == false`. Look up popover buttons by label or `widget_name` via `descendants(&popover)`.
6. **Preserve panic locations across a shared GTK thread:**
   - If tests dispatch closures onto a long-lived `OnceLock` GTK thread, `std::panic::resume_unwind` skips the panic hook and the worker thread writes into the *first* test's already-dropped `libtest` capture sink—silently swallowing every failure message.
   - Always record `PanicHookInfo::to_string()` inside a chained panic hook for the GTK thread and re-`panic!` with that string on the owning test thread, and mark shared helpers (`until`, `button_by_label`, `resize_and_settle`) with `#[track_caller]`.

---

## 3. Rules for Python AT-SPI2 Desktop E2E Tests

Follow these rules in `tests/e2e_py_fixtures.py` and `tests/test_e2e_desktop.py`:

1. **Normalize AT-SPI role aliases in one place (`walk_tree`):**
   - Role `43` is `"ATSPI_ROLE_PUSH_BUTTON"` on Ubuntu 24.04 (`at-spi2-core` 2.52) and `"ATSPI_ROLE_BUTTON"` on Arch (`at-spi2-core` 2.56+). Always normalize `"ATSPI_ROLE_PUSH_BUTTON"` → `"ATSPI_ROLE_BUTTON"` when building node metadata.
2. **Handle `GtkMenuButton` carefully on GTK 4.14.2:**
   - `GtkMenuButton` exposes both an outer `ATSPI_ROLE_BUTTON` and an inner `ATSPI_ROLE_TOGGLE_BUTTON`. On GTK 4.14.2 the outer node's `activate` action is a no-op, and popover children opened via AT-SPI `do_action` may not appear in the AT-SPI tree.
   - Target `roles=["ATSPI_ROLE_TOGGLE_BUTTON"]` for headerbar menu buttons (`More`, `Appearance`), and cover complex tweak popovers (`DXVK_HUD`, `VKD3D_CONFIG`, `MESA_VK_DEVICE_SELECT`) in Rust GTK widget tests rather than AT-SPI2 smoke tests.
3. **Focus the X11 window on WM-less Xvfb:**
   - Without a window manager, X11 windows launch unfocused; GTK 4.14 `autohide=true` popovers dismiss immediately if the parent window isn't focused. Call `focus_x11_window()` before activating toggle controls or sending keyboard events.
4. **Do not assume local host probe outcomes in live-host E2E tests:**
   - Ubuntu CI runners have stock sysctls (`vm.max_map_count=262144`, `split_lock_mitigate=1`), `llvmpipe`, and may finish assessments with clean `"Assessment complete"` (collapsing `AttemptView` via `quiet_on_clean_success`) rather than `"Partial result"`. Accept both clean completion and `"Partial result"`.

---

## 4. Rules for GitHub Actions Workflows (`.github/workflows/`)

1. **Always enable RandR on Xvfb:**
   - Use `-screen 0 1280x900x24 +extension RANDR -nolisten tcp` in both `ci.yml` and `XvfbBridge`. Without `+extension RANDR`, GTK 4.14 logs `gdk_monitor_get_geometry: assertion 'GDK_IS_MONITOR (monitor)' failed`, which aborts tests running with `G_DEBUG=fatal-criticals`.
2. **Install runtime icon/SVG packages and force Cairo software rendering:**
   - Install `librsvg2-common adwaita-icon-theme hicolor-icon-theme` alongside `libgtk-4-dev libadwaita-1-dev xvfb`.
   - Set `GTK_A11Y=none GSK_RENDERER=cairo LIBGL_ALWAYS_SOFTWARE=1` for Rust GTK widget test runs.
3. **Run CI Rust test suites single-threaded (`-- --test-threads=1`):**
   - Prevents timing flakes on shared 4-vCPU runners.
4. **Emit concise `::error::` annotations (respecting GitHub's 10-annotation cap):**
   - GitHub truncates check-run annotations after 10 per step. Extract only real panic/failure summary lines (`---- <test> stdout ----` or `FAIL:` / `AssertionError:`) — never pipe noisy `Gdk-CRITICAL` lines into `::error::` before test failure lines.
5. **Verify pinned third-party action SHAs before committing:**
   - Confirm each SHA resolves via `https://api.github.com/repos/<owner>/<repo>/commits/<sha>` (HTTP 200) and validate workflow YAML with `python3 -c 'import yaml; yaml.safe_load(open(...))'`.
6. **AppImage portability across Ubuntu 24.04 → Arch/CachyOS (`quick-sharun`):**
   - Never set `USE_HOST_DRIVERS=1` on an Ubuntu 24.04-built GTK4 AppImage: `cross-libc-dlopen` loads host `/usr/lib/libEGL_mesa.so.0` (requiring newer Wayland symbols like `wl_fixes_interface` and newer glibc) alongside bundled Ubuntu `libwayland-client.so.0` + glibc 2.39, crashing on Arch with `Inconsistency detected by ld.so: dl-lookup.c: 106`.
   - Keep `USE_HOST_DRIVERS=0`, `DEPLOY_OPENGL=0`, `DEPLOY_VULKAN=0`, ship `AppDir/bin/10-gsa-renderer.hook` to default `GSK_RENDERER=cairo` unless overridden, and run the `release.yml` AppImage GUI smoke test *without* passing `GSK_RENDERER=cairo` externally.

---

## 5. Local Pre-Push Emulation (Arch → Xvfb X11)

Never rely on bare `xvfb-run` from a Wayland desktop—GTK prefers `WAYLAND_DISPLAY` if it is still set! Always strip Wayland/session vars and force Cairo:

```bash
CLEAN_HOME=$(mktemp -d)
trap 'rm -rf "$CLEAN_HOME"' EXIT
env -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS \
    -u XDG_SESSION_TYPE -u XDG_CURRENT_DESKTOP -u DESKTOP_SESSION \
    RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" HOME="$CLEAN_HOME" \
    GTK_A11Y=none GSK_RENDERER=cairo LIBGL_ALWAYS_SOFTWARE=1 \
    xvfb-run -a -s "-screen 0 1280x900x24 +extension RANDR -nolisten tcp" \
    cargo test --locked -p gsa-desktop --all-features -- --ignored --test-threads=1
```

For the bounded AT-SPI2 smoke suite:

```bash
python3 -I -B -m unittest discover -s tests -p "test_e2e_desktop.py" \
  -k test_t1_f9_library_discovery_search_and_launcher_filter_pills \
  -k test_t1_f10_attempt_view_status_and_recovery_ui \
  -k test_t2_desktop_tweaks_filter_stage_and_clear \
  -k test_t2_desktop_gamescope_presets_and_toggle -v
```

---

## 6. Fast CI Diagnosis Playbook

1. **If `gh` CLI is installed:** run `gh run view <run-id> --log-failed` to get the full failing step output immediately.
2. **Without `gh` (unauthenticated public REST API):**
   - List runs: `GET /repos/<owner>/<repo>/actions/runs?per_page=10`
   - List jobs & failed step numbers: `GET /repos/<owner>/<repo>/actions/runs/<run_id>/jobs`
   - Read failure annotations: `GET /repos/<owner>/<repo>/check-runs/<job_id>/annotations`
   - Remember: annotations are returned newest-first and capped at 10 per step.
