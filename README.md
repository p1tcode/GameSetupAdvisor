# GameSetupAdvisor

A Linux® desktop app (**GTK4 + libadwaita**) and CLI (`gsadvisor`) that inspects your installed games, flags setup conflicts with pinned upstream sources, and manages cascading per-game launch profiles and Gamescope configurations through `gsa-run`.

> **Documentation site:** [p1tcode.github.io/GameSetupAdvisor](https://p1tcode.github.io/GameSetupAdvisor/) (built from [`docs/`](docs/SUMMARY.md) via `mdBook`).

## Screenshots

| Game Library (Light) | 4-Tab Unified Workspace (Dark) |
| --- | --- |
| ![Game library view across Steam, Lutris, Heroic, and Faugus](docs/images/library-light.png) | ![Four-tab workspace showing Advice, Tweaks, Gamescope, and Diagnostics & Evidence](docs/images/workspace-dark.png) |

---

## Quick Start

### Option 1: Portable AppImage (`x86_64` — no install or Rust required)

Download `GameSetupAdvisor-*-linux-x86_64.AppImage` and its `.sha256` sidecar from [GitHub Releases](https://github.com/p1tcode/GameSetupAdvisor/releases):

```sh
sha256sum -c GameSetupAdvisor-*-linux-x86_64.AppImage.sha256
chmod +x GameSetupAdvisor-*-linux-x86_64.AppImage
./GameSetupAdvisor-*-linux-x86_64.AppImage
```

*(When you save a profile or enable `gsa-run` from the AppImage, GSA installs a persistent `gsa-run` wrapper to `~/.local/bin/gsa-run` so launchers keep working after you close the AppImage. LGPL and Cargo dependency notices are bundled inside the AppImage under `usr/share/doc/gamesetupadvisor/`.)*

### Option 2: Flatpak & Distro Packages

Packaging definitions are provided under `packaging/` for:
- **Flatpak (Flathub-ready):** `packaging/flatpak/io.github.p1tcode.GameSetupAdvisor.yml` (recommended for SteamOS, Bazzite, and immutable desktops)
- **Arch Linux / CachyOS (AUR):** `packaging/aur/PKGBUILD` (`gamesetupadvisor`) and `packaging/aur/gamesetupadvisor-bin.PKGBUILD` (`gamesetupadvisor-bin`)
- **Fedora / Nobara (COPR / RPM):** `packaging/rpm/gamesetupadvisor.spec`
- **Debian / Ubuntu (`.deb`):** `packaging/deb/build-deb.sh` and `packaging/deb/control.in`

See the [Installation guide](docs/installation.md) for package details and sandbox launcher bridge notes.

### Option 3: Build & Install from Source

**Requirements:** Linux desktop session, Rust **1.88+** (`rust-toolchain.toml` pins **1.99.1**), C toolchain, `pkg-config`, **GTK 4.14+**, **libadwaita 1.5+**.

| Distribution | Install build & desktop prerequisites |
| --- | --- |
| **Debian / Ubuntu (24.04+)** | `sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev desktop-file-utils appstream` |
| **Fedora (41+)** | `sudo dnf install gcc pkgconf-pkg-config gtk4-devel libadwaita-devel desktop-file-utils appstream` |
| **Arch Linux / CachyOS** | `sudo pacman -S --needed base-devel pkgconf gtk4 libadwaita desktop-file-utils appstream` |

```sh
git clone https://github.com/p1tcode/GameSetupAdvisor.git
cd GameSetupAdvisor

# Install release binaries (gsadvisor-desktop, gsadvisor, gsa-run), desktop entry, and icons to ~/.local
python3 scripts/install_desktop.py

# Or run directly from the checkout without installing
./scripts/dev.sh
```

Uninstall (keeps your saved profiles and snapshots):

```sh
python3 scripts/install_desktop.py --uninstall
```

---

## What It Does

### Game Library & Launchers
- **Auto-discovers games** across **Steam** (Native, Flatpak, Snap, and non-Steam `shortcuts.vdf`), **Lutris** (Native & Flatpak, SQLite + WAL YAML fallback), **Heroic** (Epic/Legendary, GOG, Amazon/Nile, Sideload — Native & Flatpak), **Faugus** (Native & Flatpak), **Bottles** (Native & Flatpak), and **itch.io**.
- **Fast library workflow:** search by title or launcher, filter by **Has suggested changes**, sort (A–Z, Needs Changes, Recently Assessed, Has Profile), or run parallel **Assess all** with live progress and **Stop**.
- **Global shortcuts:** configure **Global Tweaks Profile**, **Global Gamescope Config**, and persistent **Preferences** (`Ctrl+,`) from the main view.

### 4-Tab Game Workspace (`AdwViewSwitcher`)
Every game opens into four clear tabs with a single transactional **Review & Apply** pipeline and `AdwToast` Undo:
- **Advice:** Recommendations and anti-cheat alerts first, with **Current → Recommended** comparisons, plain-English rationale, 1-click **Stage / Apply**, and pinned technical sources across **56 active rules** (see [Rule & Check Reference](docs/reference/rules.md)).
- **Tweaks:** Unlocked immediately even before assessment, backed by **83 allowlisted Tier 1 environment variables** (`data/knowledge/env_vars.toml`), opt-in Tier 2 `custom_env` (such as validated `WINEDLLOVERRIDES`), and `game-performance` / `gamemoderun` wrappers.
- **Gamescope:** Monitor resolution/refresh auto-detection, Steam Deck `1280×800` preset, FSR/NIS/SGSR sharpness & scaler sliders, HDR, VRR, window mode, `--mangoapp`, and per-game **Clear / Off**.
- **Diagnostics & Evidence:** Searchable settings inventory, host/Vulkan/sysctl telemetry (`vm.max_map_count`, `split_lock_mitigate`, `RLIMIT_NOFILE`, filesystems, 32-bit/64-bit Vulkan ICDs), optional streamed Proton log import, **Export Diagnostics Bundle**, and local **Saved assessments** with visual diff comparison.

### Safe Launcher Wiring & `gsa-run`
- **Cascading profiles:** Global defaults (`~/.config/gamesetupadvisor/launch/global.json`) cascade into per-game overrides (`games/<id>.json`) with explicit `unset`, `disable_wrappers`, and `GSA_DISABLE=1` emergency bypass.
- **Reversible launcher setup:** Guarded offline Steam `localconfig.vdf` automation (verifies `steam`/`steamwebhelper` is stopped, acquires `flock`, preserves immutable `.gsa-orig.bak`, validates VDF round-trip) plus automatic `.bak`-protected setup for Lutris, Heroic, and Faugus.

### Anti-Cheat Mod Hygiene
- Detects leftover proxy DLLs, OptiScaler, ReShade, `fgmod`, and `.asi` injectors alongside **Easy Anti-Cheat** or **BattlEye**.
- Guarded **Quarantine** (`.gsa-quarantine/` with SHA-256 verification on restore), **Disable** (`.disabled`), and **Restore** controls in both GUI and CLI — blocked automatically while the game is running.

### Community Links & Opt-In Lookups
- **1-click links** to ProtonDB, PCGamingWiki, and upstream `umu-protonfixes`.
- **Local `umu-protonfixes`** scripts from installed Proton-GE / CachyOS builds are parsed read-only (never executed).
- **Online lookups (opt-in):** off by default; enable when desired to fetch ProtonDB summaries and upstream `umu-protonfixes` with bounded XDG caching.

---

## CLI Quick Reference

The CLI (`gsadvisor`) and wrapper (`gsa-run`) build headless without GTK/libadwaita (`--no-default-features`):

```sh
cargo build --locked --no-default-features -p gsa-cli -p gsa-run

# Discover & assess (single game or parallel --all)
./target/debug/gsadvisor discover
./target/debug/gsadvisor analyze "GAME_KEY" --json
./target/debug/gsadvisor analyze --all

# Manage gsa-run profiles & launcher wiring
./target/debug/gsadvisor profile list
./target/debug/gsadvisor profile show "GAME_KEY" --resolved
./target/debug/gsadvisor profile set "GAME_KEY" --env PROTON_LOCAL_SHADER_CACHE=1 --wrapper game-performance
./target/debug/gsadvisor profile enable-launcher "GAME_KEY" --dry-run
./target/debug/gsadvisor profile restore-launcher "GAME_KEY"

# Anti-cheat mod remediation
./target/debug/gsadvisor remediate "GAME_KEY" --quarantine
./target/debug/gsadvisor remediate "GAME_KEY" --restore

# Opt-in online lookups & redacted bug-report bundle
./target/debug/gsadvisor network status
./target/debug/gsadvisor debug-bundle
./target/debug/gsadvisor completions bash

# Preview gsa-run without launching
./target/debug/gsa-run --dry-run --game "GAME_KEY" -- /bin/echo test
```

*(Exit codes for `analyze`: `0` complete, `3` partial coverage, `4` blocked by running game, `5` aborted mid-collection.)*

---

## Safety & Privacy

- **Read-only inspection:** Discovery and assessment run unprivileged, never modify game files, and never execute inspected scripts or binaries.
- **Explicit writes only:** Profile edits, launcher updates (`O_NOFOLLOW` on app-owned descendants, `flock`, atomic replacement, `.gsa-orig.bak`), and mod remediation happen only on explicit confirmation.
- **Offline by default:** Zero telemetry, zero API keys, and strictly opt-in online lookups (`CurlTransport -q` + HTTPS redirect allowlist).
- **Hard-denied variables:** Dangerous loader/shell/runtime variables (`LD_PRELOAD`, `LD_LIBRARY_PATH`, `PATH`, `BASH_ENV`, `WINEPREFIX`, etc.) are blocked from `gsa-run` profiles.
- **Path redaction:** `PrivatePath` scrubs `$HOME`, `$USER`, and private paths from reports, snapshots, logs, and `debug-bundle` exports.

See [SECURITY.md](SECURITY.md) and [Privacy, Safety & Security](docs/privacy-and-security.md) for full details.

---

## Docs & Governance

- [User Guide & Reference Site](docs/SUMMARY.md) · [Installation](docs/installation.md) · [Launchers](docs/launchers.md) · [CLI Reference](docs/cli-reference.md)
- [Rules Reference](docs/reference/rules.md) · [Tweaks Reference](docs/reference/tweaks.md) · [Source Register](docs/reference/sources.md)
- [Development](docs/development.md) · [Architecture](docs/architecture.md) · [Roadmap](ROADMAP.md)
- [Contributing](CONTRIBUTING.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)
- **Release tarball:** `python3 scripts/package_release.py` (outputs to `target/dist/`).

---

## License

[MIT](LICENSE). Independent project — not affiliated with or endorsed by Valve, Wine, Lutris, Heroic, Faugus, Bottles, itch.io, GOverlay, Linus Torvalds, or the Linux Foundation. Linux® is a registered trademark of Linus Torvalds in the U.S. and other countries.
