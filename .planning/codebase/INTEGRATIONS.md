---
last_mapped_commit: 9cd31f3e025f935100b98921f4980e66073b076a
last_mapped_at: 2026-11-01
---
# External Integrations

**Analysis Date:** 2026-11-01

## APIs & External Services

**Live network services:**
- Not detected in the application. There is no HTTP client, remote API SDK, LLM provider, account login, telemetry endpoint, or online knowledge-refresh implementation. The runtime operates on local inputs and compiled-in knowledge (`Cargo.toml`, `src/collection/io.rs`, `src/catalog.rs`, `src/advice/catalog.rs`, `src/collection/nvapi.rs`).
- Network-aware knowledge retrieval, cache refresh, and related controls in `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md` are design-only. Do not describe them as implemented integrations; the actual command surface is in `src/cli/mod.rs`.

**Local launcher integrations:**

All launcher clients are custom read-only filesystem adapters, not official SDKs. The format versions below are scoped compatibility contracts, not a claim that the installed launcher version is always detected (`src/collection/discovery.rs`, `src/collection/adapters.rs`).

- **Steam — native and Flatpak.** Discovers installed games and support tools, reads launch-option declarations, resolves configured compatibility tools, and distinguishes native Linux selection from Proton and Steam Linux Runtime (`src/collection/discovery.rs`, `src/collection/adapters.rs`, `src/collection/steam.rs`, `src/collection/steam_execution.rs`).
  - SDK/Client: custom text KeyValues/VDF and bounded binary appinfo v28/v29 parsers (`src/collection/formats.rs`, `src/collection/appinfo.rs`).
  - Inputs: `steamapps/libraryfolders.vdf`, `steamapps/appmanifest_*.acf`, `appcache/appinfo.vdf`, `config/config.vdf`, and `userdata/<account>/config/localconfig.vdf`, relative to discovered Steam/library roots (`src/collection/discovery.rs`, `src/collection/adapters.rs`, `src/collection/steam.rs`).
  - Native roots: `$XDG_DATA_HOME/Steam`, `~/.steam/root`, and `~/.steam/steam`; Flatpak roots are under `~/.var/app/com.valvesoftware.Steam/` (`src/collection/discovery.rs`).
  - Auth: none; requires local file access. Conflicting or unreadable account configurations produce a coverage gap rather than guessing an active account. Appinfo access-token/header fields are discarded (`src/collection/adapters.rs`, `src/collection/appinfo.rs`).

- **Faugus Launcher — native and Flatpak, 2.5.4/2.5.5 format subset.** Reads game identity, launcher/global environment declarations, launch arguments, prefix, selected runner, and requested MangoHud/GameMode flags (`src/collection/discovery.rs`, `src/collection/adapters.rs`).
  - SDK/Client: custom JSON adapter; synthetic format fixtures are in `tests/fixtures/faugus/2.5.4/` and `tests/fixtures/faugus/2.5.5/` (`src/collection/adapters.rs`).
  - Inputs: `games.json` under the launcher's data root; `config.json` and `envar.json` under its configuration root. Native roots are `$XDG_DATA_HOME/faugus-launcher` and `$XDG_CONFIG_HOME/faugus-launcher`; Flatpak application ID is `io.github.Faugus.faugus-launcher` (`src/collection/discovery.rs`, `src/collection/adapters.rs`).
  - Limits: arbitrary pre/post-launch commands and add-app chains remain unclear; unresolved named/latest runners do not trigger speculative reads of another launcher integration (`src/collection/adapters.rs`).
  - Auth: none; local filesystem permissions only (`src/collection/io.rs`).

- **Lutris — native and Flatpak, 0.5.22 library/YAML subset.** Uses installed, non-hidden library entries when the database is available, then projects supported game/runner configuration (`src/collection/discovery.rs`, `src/collection/lutris_library.rs`, `src/collection/adapters.rs`).
  - SDK/Client: custom restricted YAML parser plus `rusqlite` 0.40.2 for a bounded in-memory SQLite copy (`Cargo.toml`, `src/collection/formats.rs`, `src/collection/lutris_library.rs`).
  - Inputs: `lutris.conf`, `pga.db`, `games/*.yml`, `system.yml`, and `runners/<runner>.yml`. The configuration root prefers `$XDG_CONFIG_HOME/lutris`, otherwise `$XDG_DATA_HOME/lutris`; Flatpak application ID is `net.lutris.Lutris` (`src/collection/discovery.rs`, `src/collection/lutris_library.rs`, `src/collection/adapters.rs`).
  - Limits: configuration collection accepts `wine`/`linux` runners; full runner defaults are not collected. A missing database permits an explicitly gapped configuration fallback; unsafe/unreadable/ambiguous databases do not silently fall back (`src/collection/discovery.rs`, `src/collection/adapters.rs`).
  - Auth: none; local filesystem permissions only. No connection to Lutris's web service (`src/collection/io.rs`, `src/collection/lutris_library.rs`).

- **Heroic Games Launcher — native and Flatpak, 2.22.4 Legendary subset.** Discovers Epic/Legendary installations and reads selected/default environment, Wine prefix/version paths, and requested MangoHud/GameMode flags (`src/collection/discovery.rs`, `src/collection/adapters.rs`).
  - SDK/Client: custom JSON adapter, not Epic, GOG, or Amazon APIs (`src/collection/adapters.rs`, `tests/fixtures/heroic/2.22.4/`).
  - Inputs: `legendaryConfig/legendary/installed.json`, `config.json`, and `GamesConfig/<id>.json` under `$XDG_CONFIG_HOME/heroic`; Flatpak application ID is `com.heroicgameslauncher.hgl` (`src/collection/discovery.rs`, `src/collection/adapters.rs`).
  - Limits: global configuration versions are absent/`v0`; game versions are absent/`v0`/`v0.1`. Non-Epic stores and unsupported defaults/wrapper behavior remain explicit gaps (`src/collection/adapters.rs`).
  - Auth: none; reads local installation/configuration metadata without logging into storefronts (`src/collection/io.rs`, `src/collection/adapters.rs`).

**Integration-instance policy:**
- Eight independently configurable IDs: `steam-native`, `steam-flatpak`, `faugus-native`, `faugus-flatpak`, `lutris-native`, `lutris-flatpak`, `heroic-native`, and `heroic-flatpak` (`src/collection/discovery.rs`).
- Policies are `auto` by default, `enabled` to report a missing instance, or `disabled` to skip it. Change policies through `integrations INSTANCE POLICY`; they are private application JSON, not launcher modifications (`src/cli/mod.rs`, `src/collection/policy.rs`).
- Flatpak installations map configuration/data through `~/.var/app/<application-id>/config` and `data`, with a Steam-specific extra root. The advisor reads these from the host; it does not call the Flatpak CLI (`src/collection/discovery.rs`, `src/collection/io.rs`).

**Runner, graphics-component, and wrapper inputs:**
- **Proton/Wine/Steam Linux Runtime:** selected compatibility-tool metadata, runner `version` and `proton` files, Steam `compatdata/<appid>/pfx`, and bounded component selection. Exact script/component hashes identify only the matched artifacts, not effective runtime use or the entire runner build (`src/collection/steam.rs`, `src/collection/steam_execution.rs`, `src/collection/adapters.rs`, `src/collection/runner.rs`, `src/collection/selection.rs`).
- **DXVK, VKD3D, DXVK-NVAPI:** local configuration/declarations and statically inspected PE artifacts. Embedded release references identify DXVK-NVAPI 0.9.2/0.9.3 and describe 0.9.3 prerequisites. No libraries are loaded, downloaded, injected, or executed (`src/collection/tools.rs`, `src/collection/nvapi.rs`, `src/inspection/pe.rs`, `data/components/dxvk-nvapi.toml`).
- **GOverlay, MangoHud, GameMode, gamescope, and CachyOS wrappers:** literal launch-chain recognition, supported `bgmod`/`fgmod` projections, `bgmod.conf`, explicit MangoHud configuration, and requested launcher flags. This is configuration evidence, not a runtime hook or process launch (`src/collection/chain.rs`, `src/collection/fgmod.rs`, `src/collection/tools.rs`, `src/collection/adapters.rs`).
- **DXVK configuration:** reads an explicitly declared `DXVK_CONFIG_FILE`, otherwise game-local `dxvk.conf`; projects a narrow allowlist of latency/sync/frame-rate keys. MangoHud reads only an explicitly selected `MANGOHUD_CONFIGFILE` for supported settings (`src/collection/tools.rs`).
- Route new local integration reads through the bounded `Host`/`ReadOnly` interface. It exposes only read/list/root-resolution operations, with no command, network, or write capability (`src/collection/io.rs`).

**Game-specific saved configuration:**
- **Counter-Strike 2:** Steam App ID 730, single-account `userdata/<account>/730/local/cfg/cs2_video.txt`, VDF video schema version 16. Collects saved display/GPU identifiers, resolution, VSync, and low-latency values, not active renderer state (`src/collection/cs2.rs`).
- **Space Marine 2:** Steam App ID 2183900, selected Wine prefix's `drive_c/users/steamuser/AppData/Local/Saber/Space Marine 2/storage/user/<account>/MainLocal/config/platform_usr_settings.cfg`. Reads a narrow JSON saved-frame-generation declaration and rejects ambiguous account selection (`src/collection/space_marine_2.rs`).
- **Unreal-style settings:** optional game-local `Config/DefaultGameUserSettings.ini` and supported `Saved/Config/*/GameUserSettings.ini` locations; only VSync and integral frame-limit declarations are projected. These probes do not establish engine identity or effective configuration precedence (`src/collection/tools.rs`).

**Linux host interfaces:**
- `/proc` same-user metadata powers startup detection; `/proc/sys/kernel/osrelease` supplies the kernel version. The guard reads process identity/arguments and visibility information, not game memory (`src/guard/procfs.rs`, `src/guard/mod.rs`, `src/collection/system.rs`).
- `/sys/bus/pci/devices`, resolved `/sys/devices` paths, driver links, and `/sys/module/<driver>/version` supply GPU vendor/device/driver facts. `/usr/share/vulkan/icd.d/*.json` supplies declared API versions, not runtime Vulkan capability probing (`src/collection/system.rs`).
- `/etc/os-release` is narrowly parsed for SteamOS/Steam Deck compatibility-tool selection. `XDG_SESSION_TYPE` is accepted only as an `x11`/`wayland` declaration (`src/collection/steam.rs`, `src/collection/system.rs`).
- Auth: ordinary host-user permissions; guarded collection rejects root and insufficient host visibility rather than requesting elevation (`src/guard/procfs.rs`).

**Source/reference metadata, not live APIs:**
- GitHub/upstream documentation and release URLs are stored as provenance with revisions and artifact hashes. Examples include Valve Proton, CachyOS Proton, VKD3D forks, DXVK-NVAPI, NVIDIA documentation, and mirrored game convars; these URLs are not fetched during assessment (`data/settings/catalog.toml`, `data/knowledge/advice.toml`, `data/components/dxvk-nvapi.toml`, `src/collection/mod.rs`).
- JSON Schema `$id` URLs are contract identifiers, not proof of a hosted service or runtime callback. Tests validate checked-in schemas locally (`schemas/report-v1.json`, `schemas/automatic-v2.json`, `tests/report_contract.rs`).

## Data Storage

**Databases:**
- **SQLite — external Lutris library input only.** There is no application database server, ORM, or database connection environment variable (`Cargo.toml`, `src/collection/lutris_library.rs`, `src/storage.rs`, `src/snapshots/store.rs`).
  - Connection: bytes from `$XDG_DATA_HOME/lutris/pga.db`, or the supported absolute `pga_path` in Lutris configuration; Flatpak uses its mapped data root. SQLite itself receives no launcher filesystem path (`src/collection/lutris_library.rs`, `src/collection/discovery.rs`).
  - Client: `rusqlite` 0.40.2 with bundled SQLite. Opens an in-memory connection, applies defensive/query-only limits and a progress handler, then deserializes a read-only database copy (`Cargo.toml`, `src/collection/lutris_library.rs`).
  - Boundaries: maximum 16 MiB database, ordinary stored tables only, at most 4096 projected game entries; WAL/SHM/journal sidecars and changing copies are rejected. The query includes installed games and excludes the `.hidden` category (`src/collection/lutris_library.rs`).

**File Storage:**
- Local filesystem only; no object storage or synchronization service is implemented (`src/storage.rs`, `src/collection/policy.rs`, `src/snapshots/store.rs`).

| Application-owned data | Runtime location | Contract and source |
| --- | --- | --- |
| Manual registrations/profiles | `$XDG_CONFIG_HOME/gamesetupadvisor/registrations/<game>.<profile>.json` | Create-only JSON, 64 KiB cap; private envelope retains the supplied raw installation path (`src/storage.rs`). |
| Integration policies | `$XDG_CONFIG_HOME/gamesetupadvisor/integrations.json` | Up to 16 KiB on load; locked, synchronized, atomic replacement (`src/collection/policy.rs`). |
| Captured assessments | `$XDG_DATA_HOME/gamesetupadvisor/snapshots/<id>.json` | Immutable, canonical, integrity-checked JSON; 4 MiB per snapshot; contains the redacted automatic report (`src/snapshots/store.rs`, `src/snapshots/mod.rs`). |
| Local comparison identity | `$XDG_DATA_HOME/gamesetupadvisor/snapshots/local-instance.json` | Random local identity from `/dev/urandom`, not an account or authentication token (`src/snapshots/store.rs`). |
| User experience marks | `$XDG_STATE_HOME/gamesetupadvisor/snapshot-marks/<id>.json` | Separate mutable marks, published atomically without altering the saved report (`src/snapshots/store.rs`). |

- XDG defaults are `~/.config`, `~/.local/share`, and `~/.local/state`. New application directories/files use owner-only modes, with descriptor-relative no-follow access; history additionally checks ownership, permissions, and link count (`src/storage.rs`, `src/collection/policy.rs`, `src/snapshots/store.rs`).
- Knowledge is bundled from repository TOML files, not a writable per-user knowledge database (`src/catalog.rs`, `src/advice/catalog.rs`, `src/collection/nvapi.rs`).

**Caching:**
- No persistent network cache or Redis/memcached service is implemented. Knowledge caching/refresh described in the advisor design is not wired into the CLI (`Cargo.toml`, `src/cli/mod.rs`, `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md`).
- PE inspection uses `object::read::ReadCache` behind an application-enforced 64 MiB payload budget and 4096-request bound. This is ephemeral per-inspection memory, not an external cache (`src/inspection/reader.rs`).
- Steam appinfo is a launcher-owned cache consumed as an input, while snapshots are application history rather than cached online responses (`src/collection/appinfo.rs`, `src/snapshots/store.rs`).

## Authentication & Identity

**Auth Provider:**
- Not applicable: no user login, OAuth, API key, service account, or remote identity provider is implemented (`Cargo.toml`, `src/cli/mod.rs`, `src/collection/io.rs`).
- Access control is the operating-system user and filesystem boundary. Guarded collection scans same-real-UID processes and refuses root/insufficient host visibility; application history validates user ownership (`src/guard/procfs.rs`, `src/snapshots/store.rs`).
- Discovered-game keys include an instance prefix and a truncated SHA-256 of local identity/path; numeric Steam App IDs can also appear. These are local selection identifiers, not auth credentials (`src/collection/discovery.rs`).
- Shareable output serializes private installation paths as `$GAME`; other collection outputs use redacted source/role labels. Keep raw paths confined to explicit local storage and guarded collection, and do not treat source hashes as proof of effective runtime use (`src/privacy.rs`, `src/storage.rs`, `src/collection/model.rs`, `src/collection/presentation.rs`).

## Monitoring & Observability

**Error Tracking:**
- None: no error-reporting SDK or telemetry exporter is declared. Worker failures become bounded protocol/file issues; worker stderr is suppressed rather than sent to a remote sink (`Cargo.toml`, `src/inspection/worker.rs`).

**Logs:**
- CLI diagnostics go to stderr; human-readable reports or `--json` documents go to stdout. There is no dedicated logging framework or persistent log destination (`src/cli/mod.rs`, `src/cli/snapshots.rs`, `src/reports.rs`).
- Reports carry typed coverage gaps, guard summaries, collection provenance, hashes, and knowledge versions. Use these structured fields for troubleshooting rather than adding raw paths, launch commands, or unknown environment values to logs (`src/collection/model.rs`, `src/collection/presentation.rs`, `src/inspection/model.rs`, `src/privacy.rs`, `src/launch.rs`).
- Partial/blocked/aborted collection is represented by exit codes 3/4/5 alongside reports, not necessarily a crashed command (`src/cli/mod.rs`, `src/cli/snapshots.rs`, `README.md`).

## CI/CD & Deployment

**Hosting:**
- Local Linux installation/build only. No runtime cloud host, container deployment, service unit, or publication pipeline is configured; the Cargo package has `publish = false` (`Cargo.toml`, `.github/workflows/ci.yml`, `README.md`).

**CI Pipeline:**
- GitHub Actions `Quality` workflow runs on pushes and pull requests with `contents: read`. Both jobs use ubuntu-24.04, a 20-minute timeout, Rust 1.99.1, and commit-pinned actions (`.github/workflows/ci.yml`).
- `quality` runs `python3 scripts/validate.py --group code`: formatting, checking, strict Clippy, tests, docs, binary build, fixture consistency, and synthetic CLI/lifecycle checks (`.github/workflows/ci.yml`, `scripts/validate.py`).
- `dependencies` installs cargo-deny 0.20.2 and runs the shared dependency group for the application and fuzz workspace. Registry downloads/advisory updates are development-only network dependencies, separate from the offline application (`.github/workflows/ci.yml`, `scripts/validate.py`, `deny.toml`, `docs/development.md`).
- No deploy credentials, deployment job, artifact upload, or automated release step is declared in the workflow (`.github/workflows/ci.yml`).

## Environment Configuration

**Required env vars:**

| Variable | Required/default behavior | Consumer |
| --- | --- | --- |
| `HOME` | Required by launcher discovery/policy path construction; also supplies fallbacks for private storage. Must be absolute for discovery. | `src/collection/discovery.rs`, `src/collection/policy.rs`, `src/storage.rs`, `src/snapshots/store.rs` |
| `XDG_CONFIG_HOME` | Optional absolute path; defaults to `$HOME/.config`. Selects private registrations/policies and native launcher configuration roots. | `src/storage.rs`, `src/collection/discovery.rs`, `src/collection/policy.rs` |
| `XDG_DATA_HOME` | Optional absolute path; defaults to `$HOME/.local/share`. Selects history and native launcher data roots. | `src/collection/discovery.rs`, `src/snapshots/store.rs` |
| `XDG_STATE_HOME` | Optional absolute path; defaults to `$HOME/.local/state`. Stores snapshot experience marks. | `src/snapshots/store.rs` |
| `XDG_SESSION_TYPE` | Optional; only `x11` and `wayland` are accepted as configured session evidence. | `src/collection/mod.rs`, `src/collection/system.rs` |

- No remote-service variables are required. Gaming variables such as `PROTON_USE_WINED3D`, `PROTON_VKD3D_LOWLATENCY`, `DXVK_CONFIG_FILE`, and `MANGOHUD_CONFIGFILE` are parsed from supplied/launcher configuration, not silently inherited as current game facts from the advisor's shell (`src/launch.rs`, `src/collection/adapters.rs`, `src/collection/tools.rs`).
- Runtime `.env` loading is not detected. The inspection worker explicitly clears its inherited environment (`Cargo.toml`, `src/inspection/worker.rs`).

**Secrets location:**
- No application credential store is implemented or required; the configured integration boundary is local files, not authenticated APIs (`Cargo.toml`, `src/collection/io.rs`).
- Private installation paths are retained only in application registration envelopes; shareable reports use redacted types. Do not copy launcher account data or arbitrary environment values into report/catalog documents (`src/storage.rs`, `src/privacy.rs`, `src/launch.rs`, `src/collection/appinfo.rs`).
- The CI workflow declares no repository secret references or deployment-token configuration (`.github/workflows/ci.yml`).

## Webhooks & Callbacks

**Incoming:**
- None. The application exposes CLI commands and an internal worker entry flag, not an HTTP listener or webhook endpoint (`src/cli/mod.rs`, `src/inspection/worker.rs`, `Cargo.toml`).

**Outgoing:**
- None. Report emission is stdout/local history; there is no HTTP callback, webhook delivery, or external post-analysis command (`src/cli/mod.rs`, `src/cli/snapshots.rs`, `src/collection/io.rs`, `src/snapshots/store.rs`).
- Launcher pre/post scripts and wrappers are configuration inputs only. Unsupported command chains create uncertainty; they are never executed as callbacks by the advisor (`src/collection/adapters.rs`, `src/collection/chain.rs`).

---

*Integration audit: 2026-11-01*
