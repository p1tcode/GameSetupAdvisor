# GameSetupAdvisor

A Linux® desktop app and CLI that inspects your installed games, flags setup conflicts, and manages per-game launch tweaks and Gamescope configs — built with **Rust, GTK4, and libadwaita**.

---

## Quick Start

### Option 1: Download the AppImage (easiest — no Rust or install required)

Grab the latest `GameSetupAdvisor-*-linux-x86_64.AppImage` from [GitHub Releases](https://github.com/p1tcode/GameSetupAdvisor/releases):

```sh
chmod +x GameSetupAdvisor-*-linux-x86_64.AppImage
./GameSetupAdvisor-*-linux-x86_64.AppImage
```

*(When you save a profile or enable `gsa-run` inside the AppImage, GSA automatically installs a persistent `gsa-run` binary to `~/.local/bin/gsa-run` so launchers keep working after you close the AppImage.)*

### Option 2: Build & install from source

**Requirements:** Linux desktop session, Rust **1.99.1** (`rustup`), C toolchain, `pkg-config`, **GTK 4.14+**, **libadwaita 1.5+**.

```sh
git clone https://github.com/p1tcode/GameSetupAdvisor.git
cd GameSetupAdvisor

# Install release binaries + app menu entry + session PATH (no sudo required)
python3 scripts/install_desktop.py

# Or run directly from the repo without installing
./scripts/dev.sh
```

Uninstall (keeps your saved profiles and snapshots):

```sh
python3 scripts/install_desktop.py --uninstall
```

---

## What It Does

### Game Library
- **Auto-discovers games** across **Steam**, **Lutris**, **Faugus**, and **Heroic** (Epic, GOG, Amazon, Sideload — Native & Flatpak) with local cover art.
- **Fast filtering:** search by title/launcher, filter by **Has suggested changes**, or run **Assess all** with live progress and **Stop**.
- **Global shortcuts** on the main screen for **Global Tweaks Profile** and **Global Gamescope Config**.

### Setup Advice & Inspection
- **Current → Recommended** side-by-side guidance with plain-English explanations, undo steps, and pinned technical sources.
- **Checks what matters:** Proton/Wine flags, DXVK / VKD3D-Proton / NVAPI, shader caches, GPU selectors, CPU power wrappers (`game-performance`, GameMode, ananicy-cpp, falcond), and Unreal `d3d12core` crash dumps.
- **Inspect mode:** searchable settings inventory, system/Vulkan diagnostics, optional Proton log import, and local **Saved assessments** with visual diff comparison.

### Tweaks, Gamescope & `gsa-run`
- **Cascading profiles:** set shared defaults globally (`~/.config/gamesetupadvisor/launch/global.json`) and override or `unset` per game (`games/<game_key>.json`).
- **Curated catalog:** 76 allowlisted environment variables + `game-performance` and `gamemoderun` wrappers, filtered by **Active**, **Compatible**, or **All**.
- **Dedicated Gamescope tab:** configure resolution, upscaling/FSR sharpness, HDR, VRR, window mode, and cursor options globally or per game — plus a **1-click Gamescope toggle** on every game workspace.
- **Safe launcher wiring:** automatic 1-click enable/disable/rollback (`.bak` backups) for **Lutris**, **Heroic**, and **Faugus**; add `gsa-run %command%` once on **Steam**.

### Anti-Cheat Mod Hygiene
- Detects leftover proxy DLLs, OptiScaler, ReShade, `fgmod`, and `.asi` injectors next to **Easy Anti-Cheat** or **BattlEye**.
- Guarded **Quarantine** (`.gsa-quarantine/` with SHA-256 manifest), **Disable** (`.disabled`), and **Restore** controls — blocked automatically if the game is running.

### Community & Protonfixes
- **1-click links** to ProtonDB, PCGamingWiki, and upstream `umu-protonfixes` right in every game workspace.
- **Local `umu-protonfixes`** scripts from installed Proton-GE / CachyOS builds are parsed read-only (never executed).
- **Online lookups (opt-in):** disabled by default; flip the toggle to fetch live ProtonDB ratings and upstream `umu-protonfixes` scripts.

---

## CLI Quick Reference

The CLI (`gsadvisor`) and wrapper (`gsa-run`) work headless without GTK/libadwaita:

```sh
cargo build --locked --bin gsadvisor --bin gsa-run

# Discover & assess
./target/debug/gsadvisor discover
./target/debug/gsadvisor analyze "GAME_KEY" --json

# Manage gsa-run profiles & launcher wiring
./target/debug/gsadvisor profile show "GAME_KEY" --resolved
./target/debug/gsadvisor profile set "GAME_KEY" --env PROTON_LOCAL_SHADER_CACHE=1 --wrapper game-performance
./target/debug/gsadvisor profile enable-launcher "GAME_KEY"
./target/debug/gsadvisor profile restore-launcher "GAME_KEY"

# Anti-cheat mod remediation
./target/debug/gsadvisor remediate "GAME_KEY" --quarantine
./target/debug/gsadvisor remediate "GAME_KEY" --restore

# Opt-in online lookups (off by default)
./target/debug/gsadvisor network status
./target/debug/gsadvisor network enable
./target/debug/gsadvisor network lookup "GAME_KEY"

# Preview gsa-run without launching
./target/debug/gsa-run --dry-run --game "GAME_KEY" -- /bin/echo test
```

*(Exit codes for `analyze`: `3` partial coverage, `4` blocked, `5` aborted.)*

---

## Safety & Privacy

- **Read-only inspection:** assessments run unprivileged, never modify game files, and never execute scanned scripts or binaries.
- **Explicit writes only:** profile edits, launcher config updates (atomic writes + `.bak` backups + `O_NOFOLLOW`/`flock`), and mod quarantine/disable only happen when you confirm.
- **Offline by default:** zero telemetry, no API keys, no LLM required. Online ProtonDB / `umu-protonfixes` lookups stay off unless you opt in.
- **Strict allowlist:** unsafe variables (`LD_PRELOAD`, `PATH`, `WINEDLLOVERRIDES`, `WINEPREFIX`) are never allowed in `gsa-run` profiles.

---

## Docs & Packaging

- [Development setup](docs/development.md) · [Architecture](docs/architecture.md) · [Contributing](CONTRIBUTING.md)
- [Reviewed advice](docs/advice-review.md) · [Sources](docs/sources.md) · [Plan](PLAN.md)
- **Release tarball:** `python3 scripts/package_release.py` (outputs to `target/dist/`).

---

## License

[MIT](LICENSE). Independent project — not affiliated with or endorsed by Valve, Wine, Lutris, Heroic, Faugus, GOverlay, Linus Torvalds, or the Linux Foundation. Linux® is a registered trademark of Linus Torvalds in the U.S. and other countries.
