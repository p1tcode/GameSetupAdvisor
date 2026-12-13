# GameSetupAdvisor Roadmap

This document tracks shipped milestones, current architectural capabilities, and upcoming public work.

## Vision

Help Linux gamers understand and improve per-game configurations using deterministic, read-only inspection, primary-source-backed advice, and safe, reversible opt-in `gsa-run` launch profiles — across both a modern GTK4/libadwaita desktop app and a headless CLI.

## Shipped & Active Capabilities

### Core Architecture & Reliability
- **10-crate Cargo workspace** (`gsa-storage`, `gsa-launch`, `gsa-run`, `gsa-core`, `gsa-collect`, `gsa-advice`, `gsa-snapshots`, `gsa-workspace`, `gsa-cli`, `gsa-desktop`) with `unsafe_code = "forbid"` everywhere and a sub-1 MB zero-SQLite `gsa-run` wrapper.
- **Fast guarded collection:** `RunningGameCheck` pre/post `/proc` verification, in-process bounded PE/ELF inspection (`object`), shared `HostSnapshot` + single-pass `GameTreeIndex`, and bounded parallel **Assess all**.
- **Symlink- & filesystem-safe storage:** `open_user_dir_pinned` supporting immutable/atomic distros (Bazzite / Fedora Silverblue `/home -> var/home`) and `DT_UNKNOWN` `statat` fallback (FUSE, NTFS-3G, exFAT, overlayfs).
- **Diagnostics & structured logging:** `thiserror` error types, `tracing` path-redacted in-memory ring buffer, and user-initiated `gsadvisor debug-bundle` / Desktop **Export Diagnostics Bundle**.

### Desktop Experience & CLI
- **Unified 4-tab `AdwViewSwitcher` workspace:** **Advice**, **Tweaks**, **Gamescope**, and **Diagnostics & Evidence**, with Tweaks/Gamescope unlocked immediately on unassessed games.
- **Event-driven GTK4/libadwaita loop:** `async_channel` messaging (0% idle CPU), `gio::spawn_blocking` I/O, in-place row updates, `gdk::Texture` LRU cover cache, persistent `AdwPreferencesDialog` (`Ctrl+,`), and transactional `ProfileChangeSet` + `AdwToast` Undo.
- **CLI parity (`gsadvisor`):** `analyze --all`, `profile list` / Gamescope / splash flags, `--dry-run`, `snapshot remove`, `remediate`, `network`, `debug-bundle`, `completions`, and `manpage`.

### Knowledge & Launcher Ecosystem
- **Declarative Rule DSL & canonical env registry:** `data/knowledge/env_vars.toml` driving collection, advice, `gsa-run` allowlist, and `tweak_catalog`; declarative rules in `data/knowledge/rules/*.toml` covering `sched_ext`, NTFS/exFAT filesystems, `vm.max_map_count`, `split_lock_mitigate`, `RLIMIT_NOFILE`, 32-bit/64-bit Vulkan ICDs, PRIME offload, and conflicting FPS caps.
- **Pluggable `LauncherProvider` registry:** Steam (Native, Flatpak, Snap, non-Steam `shortcuts.vdf`, guarded offline `localconfig.vdf` automation), Lutris (SQLite + WAL YAML fallback), Heroic (Epic, GOG, Amazon, Sideload), Faugus, Bottles (Native & Flatpak), and itch.io.

### Distribution & Documentation
- **Distribution:** Portable `x86_64` AppImage with bundled LGPL/Cargo notices, source builds (`scripts/install_desktop.py`), and SLSA build provenance in GitHub Releases.
- **Public documentation & CI:** `mdBook` site with auto-generated rule/tweak/source references (`scripts/generate_docs.py`) and bounded multi-distro CI matrix (Ubuntu, Fedora, Arch Linux, `aarch64` cross-check, weekly `cargo-deny` / `llvm-cov` / `cargo-fuzz` smoke).

## Upcoming Focus Areas

- **Launcher & emulator expansion:** Additional standalone `umu-launcher`, Minigalaxy, and common emulator discovery providers behind `LauncherProvider`.
- **Additional declarative game & engine probes:** Expanding `data/games/*.toml` and `data/engines/*.toml` for common DX12/Vulkan config files across stores.
- **Localization (`gettext`):** Community translation workflows for desktop strings and advice summaries.
- **Additional packaging & distribution:** Published Flatpak (Flathub) and native distro packages (AUR, Fedora COPR/RPM, `.deb`).
- **Extended Wayland & accessibility testing:** Real-session screen-reader (Orca) and multi-compositor verification passes.
