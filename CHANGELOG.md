# Changelog

All notable changes to GameSetupAdvisor are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
