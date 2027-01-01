# Changelog

All notable changes to GameSetupAdvisor are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.10] - 2027-01-01

### Changed
- **Retired `bodycam.dlss_frame_generation` crash rule:** Removed the Bodycam DLSS Frame Generation crash warning after Bodycam v0.9.3 (Unreal Engine 5.7) resolved the Proton/VKD3D-Proton Frame Generation crashes, while retaining `Engine.ini` (`AllowDLSSGSwapchain`) collection and `K046` D3D12 metadata for NVIDIA Smooth Motion conflict detection (`81` active rules).

### Fixed
- **Mod remediation hashing limit for large upscaler DLLs:** Raised the streaming SHA-256 hashing cap in `gsa-actions::remediation` from 64 MiB to 512 MiB (with MiB-formatted limit errors) so quarantining, disabling, and restoring large upscaler DLLs such as XeSS 2.x `libxess.dll` and DLSS Ray Reconstruction `nvngx_dlssd.dll` succeed cleanly.

## [0.2.9] - 2026-12-20

### Added
- **Sharded Steam `appinfo` v42 (`0x0756442A`) support:** Added full binary decoding for Steam's sharded `appcache/appinfo/appinfo_XX.vdf` v42 cache across discovery, runner resolution, and host snapshots while preserving legacy monolithic `appcache/appinfo.vdf` (v28/v29) support.

### Changed
- **Refresh discovery before `Assess all`:** Clicking **Assess all** now refreshes launcher discovery first so newly installed or removed games are reflected before batch assessments run.
- **Flicker-free in-place library list reconciliation:** Replaced the full `ListStore` wipe on `Refresh` and `Assess all` with in-place diffing, keeping unchanged game cards and cover artwork bound, preserving scroll position, and transitioning smoothly inside the batch progress card without top-of-page banner jumps.

### Fixed
- **Hardened Steam support-tool exclusion (`Proton 11.0` & future runtimes):** Added `Proton 11.0` (`4628710`), additional known Proton / Steam Linux Runtime App IDs, and read-only manifest-metadata pattern fallbacks so compatibility tools never leak into the game library even when `appinfo` is absent.

## [0.2.8] - 2026-12-19

### Added
- **Compact Grid & List library views:** Added Compact Grid and List modes alongside Grid view in the desktop library, complete with mini landscape banners.
- **82-rule knowledge catalog & 9 offline host/prefix/sandbox collectors:** Added offline probes and rules covering Flatpak sandbox overrides (`--device=all`, `filesystems=`, `wayland`), GPU Resizable BAR & PCIe link width, NVIDIA kernel module health (`modeset`, `fbdev`, `PreserveVideoMemoryAllocations`, open vs proprietary), `statvfs` disk free space, Wine prefix `#arch` & `user.reg` DLL overrides, memory/swap/ZRAM health (exempting ZRAM swappiness), active PipeWire/PulseAudio daemon checks, AMD DPM stuck `low` & dual-CCD `amd_x3d_mode`, DRM connector VRR capability, standalone `umu-launcher` discovery and runtime checks, launcher EAC/BattlEye/DXVK/VKD3D/NVAPI/umu toggle checks, extended Vulkan DXR/HDR/GPL/OpticalFlow rules, NVIDIA Smooth Motion + DLSS Frame Generation conflict detection (`graphics.smooth_motion_dlss_fg_conflict`), and `graphics.gamescope_double_upscaling` with direct per-game `Stage` / `Apply…` support for GSA-managed Gamescope profiles.
- **Late-2026 options & freeform Tweaks controls:** Expanded the registry to 106 Tier-1 allowlisted variables (117 tracked), added Proton-CachyOS/GE/NVIDIA 580+/DXVK 3.x/VKD3D-Proton 3.2+/SDL3/Gamescope (`--sharpness`, `-O`/`--prefer-output`) options, upscaler version pins (`PROTON_DLSS_UPGRADE`, `PROTON_FSR4_UPGRADE`, `PROTON_XESS_UPGRADE`, `PROTON_MLFG_UPGRADE`), full `STEAM_COMPAT_CONFIG` token parsing, and validated freeform inputs alongside presets for `MANGOHUD_CONFIG`, `DXVK_CONFIG`, and `WINE_CPU_TOPOLOGY`.
- **CLI parity, conflict cleanup & optional D-Bus probes:** Unlocked `gsadvisor system-fix`, `gsadvisor rules`, `gsadvisor analyze --include-ignored`, `gsadvisor profile enable-steam-all`, and bounded `MangoHud.conf` / GOverlay `bgmod.conf` `fps_limit` conflict cleanup (`gsadvisor profile clean-fps-conflict` and Desktop button); added optional feature-gated `dbus` (`zbus`) live PPD/GameMode probes in `gsa-collect` (absent from `gsa-run`).

### Changed
- **Crate boundary & build/packaging modernization:** Extracted `crates/gsa-actions` so `gsa-collect` stays strictly read-only at the Cargo boundary; moved `ignored_rules` and `profile_changes` into `crates/gsa-workspace`; replaced hand-rolled `env_vars.toml` & game-probe loading with `build.rs` TOML codegen; adopted `clap_complete` and `clap_mangen` for completions and manpages; retired/demoted stale environment variables (`DXVK_FRAME_RATE`, `DXVK_STATE_CACHE`, `ENABLE_HDR_WSI`, `AMD_VULKAN_ICD`, `PROTON_FSR4_RDNA3_UPGRADE`, `PROTON_PREFER_SDL`, `PROTON_VKD3D_HEAP`).

### Fixed
- **Deep rule & collector hardening:** Fixed Lavapipe hex device ID matching, Mesa NVK vs NVIDIA proprietary gating, FUSE `ntfs-3g` classification, NVIDIA Gamescope FIFO VSync scoping & evidence tiering, VKD3D 3.2+ descriptor heap defaults, Intel/Zen 5 split-lock gating, FSync/ntsync `RLIMIT_NOFILE` suppression, hybrid GPU active-dGPU checks, `prefix.proton_major` downgrade/jump detection, Heroic `--framerate-limit` mapping, Lutris/Bottles/Steam shortcut collection gaps, advice priority calibration, and `proton.unsupported_flag` deduplication.
- **Desktop UX fixes:** Fixed `DXVK_CONFIG` `;` UI checkbox sync in `TweaksView` and prevented blocked/running-game reports from falsely claiming `gsa-run` is not yet enabled in the launcher.

## [0.2.7] - 2026-12-16

### Added
- **External source & multi-source overlap visibility on Advice cards:** Surfaces prominent `From: …`, `Overlap: … + …`, and amber `Conflict: … vs …` badges plus tinted callout chains showing all active configuration sources (such as GOverlay global/per-game profiles, Steam launch options, Lutris, Heroic, Faugus, and Bottles) directly on Advice and Overlapping Settings cards, as well as inside the `Already good` / no-recommendations summary card when multiple sources affect a game.
- **Explicit upscaler removal classification:** Removal cards for `PROTON_DLSS_UPGRADE`, `PROTON_XESS_UPGRADE`, and `PROTON_FSR4_*` now explicitly state why removal is suggested (`anti-cheat detected`, `no DLSS/XeSS/FSR 3.1+ DLLs found`, or GPU hardware mismatch) and reserve `High` priority strictly for anti-cheat conflicts.

### Changed
- **Per-game scoping for upscaler upgrade toggles:** Reclassified `PROTON_DLSS_UPGRADE`, `PROTON_FSR4_UPGRADE`, `PROTON_FSR4_RDNA3_UPGRADE`, and `PROTON_XESS_UPGRADE` as `PerGameOnly` so Global Profile recommendations no longer conflict with per-game DLL checks.
- **Desktop architecture & UI polish:** Refactored `DesktopController` to use explicit lifecycle/navigation state enums, unified `RequestGate` async staleness guards, a shared coalesced `SaveCoordinator`, and an extracted `preferences_dialog`; enlarged Advice section headings and subtitles; and removed the redundant hover tooltip on library game cards.

### Fixed
- **Desktop stability & panic elimination:** Removed all remaining non-test `.expect()` calls across workspace crates, fixed `RefCell` callback borrow hazards in `SettingsView`/`TweaksView`, offloaded main-thread `gsa-run` resolution, fixed an `OnlineController` save/flush race, and added regression tests covering UI state transitions, re-entrancy, and multi-source cards.

## [0.2.6] - 2026-12-16

### Fixed
- **Per-game override un-shadowing in Quick Apply and Stage:** When a recommended `GlobalDefault` setting is already saved in `global.json` but blocked by a per-game `unset`, `disable_wrappers`, or conflicting override, `build_apply_plan` and `TweaksView::stage_recommended` now automatically clear the shadowing per-game entries (and delete the per-game file if it becomes empty) instead of reporting `"No profile file changes needed — selected settings are already saved."` Inactive-wrapper Global hydration also verifies the effective merged profile before marking a recommendation `"In Global Profile"`.
- **No `Keep` baseline items in Quick Apply / Stage all:** Filtered verified `"Already good"` (`ProfileAction::Keep`) baseline items out of `active_profile_items` and `matching_profile_item` so **Stage all** and **Quick apply…** only appear when actionable GSA profile changes remain.
- **Separate `RECOMMENDED MANUAL CHANGES` section:** Split manual recommendations (in-game `.ini` settings, launcher-internal toggles, and Gamescope-vs-VSync advisories) into their own `RECOMMENDED MANUAL CHANGES` section without misleading disabled `Stage` buttons, and added an **Open Gamescope** shortcut on the NVIDIA Gamescope upscaler warning when `gsa-run` is active.
- **Gamescope NVIDIA upscaler basis wording:** Clarified the collected basis text on D3D12 and native Linux titles where `DXVK_CONFIG=dxgi.syncInterval=0` does not apply.

## [0.2.5] - 2026-12-15

### Added
- **Bodycam DLSS Frame Generation crash check (`K046` / `bodycam.dlss_frame_generation`):** Detects `AllowDLSSGSwapchain=1` in Bodycam's `GameUserSettings.ini` on NVIDIA GPUs and advises disabling DLSS Frame Generation to prevent recurring UE5/D3D12 crashes, tagged with a distinct **Game-specific advice** pill.
- **Lutris global `prefix_command: ''` shadow detection & cleanup:** Detects when a per-game Lutris YAML overrides a global `system.yml` `gsa-run` command prefix with an empty string (`''`), surfaces a clear warning on the status strip, and automatically removes the blank override (with backup) when enabling `gsa-run` globally in Lutris.
- **Disabled `Stage` button + inline guidance for manual cards:** Non-stageable recommendations (launcher toggles, in-game settings) now show a disabled `Stage` button with a tooltip explaining why and render click-path instructions inline instead of hiding them inside `Details`.

### Fixed
- **Unified Anti-Cheat Mod Conflict card:** Deduplicated the redundant `Remove or quarantine conflicting mod/proxy files` advice card, upgraded the primary **Anti-Cheat Mod Conflict** card with critical red styling (`⚠ High priority`, 4px red accent bar) plus inline `Ignore` and `Details` controls, and placed it at the top of `RECOMMENDED CHANGES`.
- **Desktop UI audit & modal polish:** Made the Apply/Review modal show running-launcher errors immediately in a sticky bottom bar with grow-only sizing (no scrollbar or toggle bounce), prevented modal backdrop double-clicks from maximizing the main window, enabled click-outside dismissal on read-only informational modals, replaced the misleading `>` chevron on `Before you change` rows with `dialog-information-symbolic`, ensured Steam manual setup always emits `gsa-run %command%` (including with GOverlay), fixed compact-width multi-pill card overflow, and offloaded blocking main-thread filesystem/`$PATH` probes in `DesktopController::report()`, `session_log_dialog`, `launcher_actions`, `tweaks_view`, and `global_profile_view`.

## [0.2.4] - 2026-12-14

### Fixed
- **GPU-accelerated smooth scrolling in portable AppImage:** Switched the `quick-sharun` AppImage build in `.github/workflows/release.yml` to its upstream `archlinux:latest` container with `USE_HOST_DRIVERS=1` and removed the forced CPU Cairo (`GSK_RENDERER=cairo` / `GDK_DEBUG=gl-disable`) workaround, restoring hardware-accelerated GTK4 scrolling on NVIDIA, AMD, and Intel GPUs while preserving compatibility across Ubuntu 24.04, Fedora 41, and rolling Arch/CachyOS (and keeping the embedded standalone `gsa-run` built against Ubuntu 24.04 glibc 2.39).
- **Multi-distro AppImage Release CI verification:** Smoke-tested the published AppImage across Ubuntu 24.04, Fedora 41, and Arch Linux containers in `.github/workflows/release.yml` without software-rendering overrides.

## [0.2.3] - 2026-12-14

### Fixed
- **Portable AppImage startup on Arch/CachyOS & rolling Mesa/Wayland distros:** Exported `GDK_DEBUG=gl-disable,vulkan-disable` (GTK 4.14) and `GDK_DISABLE=gl,vulkan` (GTK 4.16+) alongside `GSK_RENDERER=cairo` in `AppDir/bin/10-gsa-renderer.hook`, and stripped `lib/sharun-preload/cross-libc-dlopen.so` so bundled GTK 4.14 never probes or bridges newer host `libEGL_mesa.so` into Ubuntu 24.04's `ld.so` (`dl-lookup.c: 106` / `wl_fixes_interface`).
- **Cross-distro AppImage Release CI guard:** Added `scripts/smoke_test_appimage.sh` and a rolling `archlinux:latest` Docker container AppImage GUI smoke test (with Arch `mesa`, `wayland`, and `xorg-server-xvfb`) to `.github/workflows/release.yml` so cross-distro glibc/Mesa collisions fail Release CI before publishing.

## [0.2.2] - 2026-12-14

### Added
- **NVIDIA Gamescope upscaler + VSync (`FIFO`) crash advice (`graphics.gamescope_nvidia_upscale_fifo`):** Medium-priority `assess` check that detects NVIDIA GPUs paired with Gamescope resolution scaling and non-default `-F` filters (`fsr`, `nis`, `nearest`, `pixel`, `sgsr`) without `--immediate-flips` or `DXVK_CONFIG` `dxgi.syncInterval=0`, offering `DXVK_CONFIG=dxgi.syncInterval=0` (merging cleanly with existing `DXVK_CONFIG` options, Quick Apply, Tweaks staging, Ignore, and Recheck) for DXVK-capable Windows titles and Gamescope / in-game VSync guidance for native Linux and strictly D3D12-only titles.
- **Manual `gsa-run` copy boxes:** Added inline selectable copy boxes for manual `gsa-run` setup in the Advice inactive status banner, the Steam bulk setup dialog, and staged Apply dialogs.
- **Discovery coverage modal:** Replaced the cramped bottom `Discovery coverage` expander with a full scrollable modal dialog opened from the sidebar **Coverage** button.
- **Parser fuzz targets & nightly CI fuzzing:** Added `binary_vdf`, `appinfo`, and `yaml` fuzz targets alongside `pe` in `fuzz/`, with bounded nightly fuzz runs in `deep-checks`.
- **Safe snapshot retention & listing:** Added `Store::prune_keeping_newest` (protecting marked snapshots, per-game newest captures, tampered/unsafe files, and just-saved IDs), per-game byte-budgeted listing with `{entries, truncated, total}` JSON output, and a racy-clean `statat` SHA-256 fast-path in `gsa-snapshots`.

### Changed
- **Desktop readability & layout polish:** Widened the default window to `1340×840` (4 game cards across on launch), fixed toast CSS specificity so toasts render at `9.5pt` instead of `14pt` bold, and redesigned the **Anti-Cheat Mod Conflict** and **Quarantined & Disabled Mods** cards with larger body/option text, wrapped filename chips, and structured **Quarantine (Recommended)** vs **Disable in place** guidance.
- **Release & CI hardening:** Gated `release.yml` on workspace `clippy` and tests, removed `Swatinem/rust-cache` from attested release builds, pinned `mdbook@0.5.4` and scoped PR concurrency in `docs.yml`, distinguished CLI exit codes (`2` for argument/usage errors, `1` for runtime/I/O failures), and deduplicated Ubuntu desktop setup into a local composite action plus `scripts/annotate_test_failures.py`.

### Fixed
- **Gamescope `--fsr-sharpness` gating:** Only emit `--fsr-sharpness <N>` when the Gamescope upscaler filter is `fsr` or `nis`.
- **Safe `gsa-run` upgrades, paths & isolation:** Prevented older AppImages from downgrading a newer `~/.local/bin/gsa-run`, skipped Cargo `target/` paths on `PATH` while still emitting clean `gsa-run` when reachable on persistent `PATH` (falling back to `~/.local/bin/gsa-run`), moved `ensure_persistent_gsa_run` off the UI thread with retry on failure, cleared and allowlisted the launch splash environment (preserving `GSA_CONFIG_DIR`) with proper child reaping, tried every launcher ID during auto-matching, and added single-lock compare-and-swap protection to profile applies.
- **Steam, Lutris, Heroic & mod quarantine safety:** Unified single-app and bulk Steam `localconfig.vdf` patching with post-patch reader verification (including no-op checks and per-file bulk outcomes), rotated `.pre-restore.bak` backups before restoring, fixed Heroic per-game enable→disable round trips, and persisted write-ahead quarantine and restore manifests per entry so interrupted batches never strand files.
- **Unified trusted binary resolution & Vulkan loader env:** Consolidated executable validation into `gsa-storage::exec` across `gsa-run`, `curl`, and `vulkaninfo`, and forwarded sanitized `HOME`, `XDG_DATA_*`, and `VK_*DRIVER*`/`VK_ICD_FILENAMES` variables to `vulkaninfo`.
- **Desktop resilience & durability:** Made `run_bg_result` propagate worker panics so profile dialogs never stay locked, guarded `WorkspaceService` restarts with generation counters and automatic rediscovery, synchronized quit-time preference/ignored-rule flushes with `CoalescedSaver`, hardened `pkexec` drop-in rollback and exit-code reporting, preserved full directory fsync durability on profile saves while skipping dir fsync on launch receipts, and allowed lenient profile loading to strip newly denied env keys with a warning instead of dropping the whole layer.

## [0.2.1] - 2026-12-13

### Fixed
- **Portable AppImage startup on Arch/CachyOS & newer Wayland/Mesa distros:** Disabled experimental `USE_HOST_DRIVERS=1` (`cross-libc-dlopen`) in `scripts/package_appimage.py` and added `AppDir/bin/10-gsa-renderer.hook` to default `GSK_RENDERER=cairo` (overridable via `GSK_RENDERER`), preventing `ld.so: dl-lookup.c: 106` / `wl_fixes_interface` crashes when running the Ubuntu 24.04-built AppImage on newer host Mesa/Wayland stacks.
- **Ubuntu 24.04 GTK 4.14 / libadwaita 1.5 CI stability:** Settled mapped `AdwDialog`/`AdwAlertDialog` transitions before closing, enabled `+extension RANDR` on Xvfb, normalized `ATSPI_ROLE_PUSH_BUTTON` to `ATSPI_ROLE_BUTTON`, and preserved shared GTK test thread panic diagnostics.

## [0.2.0] - 2026-12-13

### Added
- **Multi-crate Cargo workspace:** Split codebase into 10 focused crates (`gsa-storage`, `gsa-launch`, `gsa-run`, `gsa-core`, `gsa-collect`, `gsa-advice`, `gsa-snapshots`, `gsa-workspace`, `gsa-cli`, `gsa-desktop`), keeping `gsa-run` under 1 MB with zero SQLite, `clap`, or `schemars` dependencies.
- **Left Navigation Rail & unified 4-tab desktop workspace:** Replaced competing Advice/Inspect modes with a calm Left Navigation Rail (**Advice**, **Tweaks**, **Gamescope**, **Diagnostics & Evidence**), borderless resting cards with tactile hover highlights, clean single-column Advice cards with severity-colored comparison tiles, top **Quick apply** (and compact Quick apply when `gsa-run` is active), persistent per-game **Ignore / Restore** for intentional recommendation overrides, guided system-fix dialogs (copyable distro-aware commands + explicit `pkexec` escalation), always-live **Profile active** and **Gamescope** rail toggles (available before or after Assess), amber staged-change row highlights & rail badges, a dedicated **`VKD3D Descriptor Heap`** 3-way control (`Auto | On | Off`), host-wide **Global Recommendations**, single transactional `ProfileChangeSet` + `AdwToast` Undo, persistent `AdwPreferencesDialog` (`Ctrl+,`) housing the launch summary popup option, keyboard shortcuts, and `gdk::Texture` LRU cover caching.
- **Declarative Rule DSL & canonical env registry:** Added `data/knowledge/env_vars.toml`, `data/knowledge/components.toml`, `data/knowledge/rules/*.toml`, and `data/games/*.toml` / `data/engines/unreal.toml`; added checks for `sched_ext` + GameMode/ananicy, NTFS/exFAT/FAT32 filesystems, `vm.max_map_count`, `split_lock_mitigate`, `RLIMIT_NOFILE`, 32-bit/64-bit Vulkan ICDs, hybrid PRIME offload, obsolete `RADV_PERFTEST` tokens, `local_protonfixes` overlaps, and conflicting FPS caps.
- **`LauncherProvider` ecosystem & offline Steam automation:** Added support for Bottles (Native & Flatpak), Steam non-Steam `shortcuts.vdf`, Snap Steam, itch.io, and guarded offline Steam `localconfig.vdf` patching with immutable `.gsa-orig.bak` backups.
- **CLI parity & diagnostics:** Added `gsadvisor analyze --all`, `snapshot remove`, `profile list`, Gamescope/splash/enabled CLI flags, `--dry-run` launcher previews, `debug-bundle` (backed by path-redacted `tracing` ring buffer + `thiserror`), `completions`, `manpage`, and `NO_COLOR` tables.
- **Release automation, CI & public docs:** Added SLSA provenance in `release.yml`, bundled LGPL/Cargo notices in AppImage, bounded multi-distro CI matrix (`ubuntu:24.04`, `fedora:41`, `archlinux:latest`, `aarch64`), `mdBook` documentation site with `scripts/generate_docs.py`, and OSS governance files (`ROADMAP.md`, `SECURITY.md`, `CHANGELOG.md`, `CODE_OF_CONDUCT.md`).

### Changed
- Replaced continuous 100ms `Guard` polling and re-exec'd GTK PE worker with `RunningGameCheck`, in-process bounded PE/ELF inspection (`object`), `HostSnapshot` batch caching, single-pass `GameTreeIndex`, and bounded parallel `AssessAll`.
- Replaced 30ms/50ms desktop polling timers with event-driven `async_channel` and `gio::spawn_blocking` I/O (0% idle CPU).
- Evolved report schema to `automatic-v3.json` and retired the unused legacy `rules.rs` engine.

### Fixed
- Fixed ancestor symlink rejection on Bazzite / Fedora Silverblue (`/home -> var/home`) and `DT_UNKNOWN` directory traversal on FUSE/NTFS-3G/exFAT/overlayfs.
- Changed `gsa-run` normal launches to fail open (warn to stderr and still launch game) while preserving fail-closed validation on `--strict` and `--dry-run`, plus `GSA_DISABLE=1` bypass.
- Fixed `remediation.rs` to fail closed on `HostVisibility`, verify SHA-256 digests on restore, flush partial manifest updates, and expose **"Restore mods…"** in the desktop UI.
- Hardened `CurlTransport` (`-q`, concurrent stderr drain, HTTPS redirect host allowlist, drop-guard cleanup) and added bounded XDG caching + retry on failed online lookups.
- Fixed upscaler & env-var rules (RDNA4/RDNA3 FSR4 gating, RTX 20+ DLSS gating, XeSS anti-cheat removal, Mesa `=1` booleans, D3D12 WineD3D check, opt-in Wayland, `MESA_VK_DEVICE_SELECT` default, `VKD3D_LOW_LATENCY_OFFSET` bounds).
- Fixed Lutris WAL fallback (`games/*.yml`), bounded YAML 1.2 parsing, streaming `appinfo.vdf` up to 128 MiB, Steam `loginusers.vdf` multi-account selection, Steam hidden-collection and leftover installer shortcut filtering, global-profile vs per-game advice diff alignment, inherited Tweaks toggle state synchronization, and `install_desktop.py` AppImage `gsa-run` collision.

## [0.1.0] - 2026-12-05

### Added
- Initial public release of GameSetupAdvisor (`gsadvisor-desktop`, `gsadvisor`, `gsa-run`).
- Read-only discovery and assessment across Steam, Lutris, Heroic, and Faugus.
- Cascading `gsa-run` launch profiles, Gamescope configuration, anti-cheat mod hygiene, local snapshot history with diff comparison, and portable x86_64 AppImage + release tarball packaging.
