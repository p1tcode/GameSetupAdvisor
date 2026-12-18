# Architecture

GameSetupAdvisor is organized as an **11-crate Cargo workspace** (`[workspace]` in root `Cargo.toml`, with `[workspace.lints.rust] unsafe_code = "forbid"` inherited across every crate and target).

## Workspace Crate Topology

| Crate | Responsibility | Key Dependencies |
| --- | --- | --- |
| `crates/gsa-storage` | XDG directories, `open_user_dir_pinned` (`O_NOFOLLOW` on app-owned descendants + `DT_UNKNOWN` `statat`), `flock`, atomic file publication preserving permissions | `rustix` |
| `crates/gsa-launch` | Cascading `gsa-run` launch profiles (`global.json` -> `games/<id>.json`), compile-time `build.rs` TOML codegen for `env_registry` (`data/knowledge/env_vars.toml`), Tier 1 allowlist + Tier 2 `custom_env` + hard-deny filter, typed `GsaGamescopeConfig`, `tweak_catalog` | `gsa-storage`, `serde`, `serde_json`, `sha2`, build-dep `toml` |
| `crates/gsa-run` | Minimal standalone `gsa-run` launch wrapper (`< 1 MB` stripped, zero SQLite/D-Bus/clap/schemars/GTK); fail-open by default (`--strict`/`--dry-run` fail-closed), `GSA_DISABLE=1` bypass | `gsa-launch`, `rustix` |
| `crates/gsa-core` | Domain models (`model.rs`, `advice_model.rs`), `launch.rs` command parser, `VersionLabel`, `PrivatePath` redaction, `thiserror` errors, `tracing` path-redacted ring buffer + `DiagnosticsBundle`, optional `schemars` | `serde`, `thiserror`, `tracing` |
| `crates/gsa-collect` | Strictly read-only `LauncherProvider` registry (Steam + `shortcuts.vdf` + Snap, Lutris, Heroic, Faugus, Bottles, itch.io), `build.rs` codegen for `data/games/*.toml` & `data/engines/*.toml`, `HostSnapshot`, `GameTreeIndex`, in-process PE/ELF inspection (`object`), `RunningGameCheck` (`guard/`), opt-in `CurlTransport` (`-q`, HTTPS allowlist, XDG cache) | `gsa-core`, `gsa-launch`, `gsa-storage`, `object`, optional `rusqlite` (`sqlite`, alias `lutris-sqlite`), optional `zbus` (`dbus`), build-dep `toml` |
| `crates/gsa-actions` | Opt-in, guarded write-side mutations: `launcher_setup` (`localconfig.vdf`, Lutris, Heroic, Faugus `gsa-run` patching with `.gsa-orig.bak`), `remediation` (anti-cheat mod quarantine/disable/restore), `system_fix` (privileged drop-in plans & `pkexec`), and `pacing_cleanup` (bounded `MangoHud.conf` / `bgmod.conf` `fps_limit` cleanup) | `gsa-core`, `gsa-launch`, `gsa-storage`, `gsa-collect`, `rustix`, `serde`, `serde_json`, `sha2`, `tracing` |
| `crates/gsa-advice` | Declarative Rule DSL (`data/knowledge/rules/*.toml`), core rules (`data/knowledge/advice.toml`), `FactView`, same-target conflict resolver, proactive rules, manual `check` compatibility | `gsa-core`, `gsa-collect`, `gsa-launch`, `toml` |
| `crates/gsa-snapshots` | Content-addressed redacted snapshot store (`snapshot-v1`), compact metadata index, offline comparison and reassessment | `gsa-core`, `gsa-storage`, `gsa-advice` |
| `crates/gsa-workspace` | Event-driven `WorkspaceService` (`async_channel`, `CancelToken`, bounded `min(4, cpus)` parallel `AssessAll`), CLI/Desktop parity (`ignored_rules`, `profile_changes`, `SteamBulkExecutor`, `PacingCleanupExecutor`), session state, `launch_builder`, redacted UI card projections | `gsa-core`, `gsa-collect`, `gsa-actions`, `gsa-advice`, `gsa-snapshots`, `gsa-launch`, `async-channel` |
| `crates/gsa-cli` | `gsadvisor` / `gamesetupadvisor` CLI (`discover`, `analyze [--all]`, `profile` incl. `enable-steam-all` & `clean-fps-conflict`, `rules`, `system-fix`, `remediate`, `network`, `snapshot`, `debug-bundle`, `completions`, `manpage`, `schema`, `register`/`check`/`inspect`) | `gsa-workspace`, `gsa-actions`, `clap`, `clap_complete`, `clap_mangen` |
| `crates/gsa-desktop` | `gsadvisor-desktop` GTK4 (`v4_14`) + libadwaita (`v1_5`) app (`desktop` feature): event-driven main loop (0% idle CPU), `gio::spawn_blocking` / `async_channel` I/O, unified 4-tab `AdwViewSwitcher`, transactional `ProfileChangeSet`, `AdwPreferencesDialog`, `gdk::Texture` LRU cover cache | `gsa-workspace`, `gsa-actions`, `gtk4`, `libadwaita`, `async-channel` |

The root `Cargo.toml` also provides a thin `gamesetupadvisor` facade package so root schema/contract integration tests and `fuzz/` targets resolve cleanly.

## Assessment & Collection Flow

1. **Discovery (`LauncherProvider`):** Enabled launcher providers read identity and index metadata read-only (including Lutris `pga.db` with `games/*.yml` fallback, Steam `loginusers.vdf` / `appinfo.vdf` / `shortcuts.vdf`, Heroic multi-store manifests, Faugus, Bottles, and itch.io).
2. **Guarded Assessment (`RunningGameCheck` + `HostSnapshot` + `GameTreeIndex`):**
   - `HostSnapshot` computes host-level GPU/PCI, `vulkaninfo`, kernel sysctl (`vm.max_map_count`, `split_lock_mitigate`, `RLIMIT_NOFILE`), controller daemons (`gamemoded`, `ananicy-cpp`, `falcond`, `sched_ext`), and Steam metadata **once** per batch.
   - `RunningGameCheck` scans `/proc` before and after collection without holding a mutex across syscalls or spawning polling threads. Assessment mode records container/namespace visibility (`HostVisibility`) as a coverage note; destructive remediation (`RunningGameCheck::start_strict` in `remediation.rs`) fails closed.
   - `GameTreeIndex` performs a single bounded depth-8 walk per game (pruning large asset trees like `Content/Paks` and `Data/Textures`), shared across binary selection, mod hygiene, and controller rule matching.
   - Static binary inspection parses PE (including delay-load imports and FSR/XeSS/DLSS/anti-cheat DLLs) and Linux ELF `DT_NEEDED` **in-process** using `object` with single-pass bounded reads and `openat2(RESOLVE_NO_SYMLINKS)` + `fstat` identity verification.
3. **Rule Evaluation & Report (`automatic-v3`):**
   - Evaluators assemble an `AutomaticReport` (`schemas/automatic-v3.json`) with cohesive nested sections (`game`, `integration`, `launch`, `system`, `inspection`, `assessment`).
   - `gsa-advice` evaluates both core catalog rules (`data/knowledge/advice.toml`) and declarative DSL rules (`data/knowledge/rules/*.toml`) over `FactView`, resolves same-target conflicts, and applies declarative game/engine probes (`data/games/*.toml`, `data/engines/*.toml`).

## Desktop UI & Transactional Apply Pipeline

- **4-Tab Workspace (`AdwViewSwitcher` / `AdwViewSwitcherBar`):** Every game opens directly to **Advice** (recommendations & anti-cheat alerts first, with 1-click Stage/Apply), **Tweaks** (in-place row updates, unlocked even before assessment), **Gamescope** (monitor auto-detect, sliders, per-game Clear/Off), and **Diagnostics & Evidence** (Settings, Diagnostics, Evidence, Saved History).
- **Single Apply Pipeline (`ProfileChangeSet`):** All profile mutations (Advice Quick Apply, Stage All, Tweaks, Gamescope, Global Profile) flow through `ProfileChangeSet` -> `ApplyProfileDialog` -> `.bak`-backed `AdwToast` Undo.
- **Background I/O & Diagnostics:** `WorkspaceService` streams progress over `async_channel` (zero idle polling timers) and shuts down cleanly via `CancelToken`. `tracing` records redacted events to a bounded in-memory ring buffer exportable via **Export Diagnostics Bundle** or `gsadvisor debug-bundle`.

## Knowledge, Contracts & Public Scope

- Authoritative machine-readable catalogs live in `data/knowledge/`, `data/games/`, `data/engines/`, and `schemas/*.json`.
- Auto-generated reference docs (`docs/reference/{rules,tweaks,sources}.md`) are produced by `scripts/generate_docs.py`.
- See [Roadmap](../ROADMAP.md) for current product scope and milestones, and [Historical Archive](archive.md) for pre-refactor design history.
