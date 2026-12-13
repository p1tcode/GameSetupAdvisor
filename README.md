# GameSetupAdvisor

Inspect your Linux® game setups, catch broken flags and anti-cheat mod conflicts, and manage clean global + per-game launch profiles through `gsa-run` — without wrestling with giant Steam launch option strings.

- **Desktop App:** GTK4 + libadwaita (`gsadvisor-desktop`)
- **CLI & Wrapper:** Headless Rust (`gsadvisor` + `gsa-run`, no GTK required)
- **Docs:** [p1tcode.github.io/GameSetupAdvisor](https://p1tcode.github.io/GameSetupAdvisor/)

| Game Library | Advice & Quick Apply |
| --- | --- |
| ![Game library](docs/images/library-dark.png) | ![Advice and Quick Apply](docs/images/workspace-dark.png) |
| **Tweaks & VKD3D Controls** | **Gamescope Compositor** |
| ![Categorized Tweaks and VKD3D Descriptor Heap](docs/images/tweaks-dark.png) | ![Gamescope compositor settings](docs/images/gamescope-dark.png) |

<sub>Also available in Light mode ([preview](docs/images/library-light.png)) with 5 built-in color themes.</sub>

---

## Try It Fast

### 1. AppImage (no install, no Rust)

Grab the latest `.AppImage` + `.sha256` from [GitHub Releases](https://github.com/p1tcode/GameSetupAdvisor/releases):

```sh
sha256sum -c GameSetupAdvisor-*-linux-x86_64.AppImage.sha256
chmod +x GameSetupAdvisor-*-linux-x86_64.AppImage
./GameSetupAdvisor-*-linux-x86_64.AppImage
```

> When you save a profile, GSA automatically installs `~/.local/bin/gsa-run` so your games keep launching cleanly even after you close the AppImage.

### 2. Flatpak & Distro Packages

Packaging recipes live in [`packaging/`](packaging/):

- **Flatpak:** `packaging/flatpak/io.github.p1tcode.GameSetupAdvisor.yml` (SteamOS, Bazzite, immutable distros)
- **Arch / CachyOS (AUR):** `packaging/aur/PKGBUILD` · `packaging/aur/gamesetupadvisor-bin.PKGBUILD`
- **Fedora / Nobara (RPM):** `packaging/rpm/gamesetupadvisor.spec`
- **Debian / Ubuntu (`.deb`):** `packaging/deb/build-deb.sh`

### 3. Build from Source

Needs **Rust 1.92+**, C compiler, `pkg-config`, **GTK 4.14+**, and **libadwaita 1.5+**.

| Distro | Dependencies |
| --- | --- |
| **Arch / CachyOS** | `sudo pacman -S --needed base-devel pkgconf gtk4 libadwaita desktop-file-utils appstream` |
| **Fedora 41+** | `sudo dnf install gcc pkgconf-pkg-config gtk4-devel libadwaita-devel desktop-file-utils appstream` |
| **Debian / Ubuntu 24.04+** | `sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev desktop-file-utils appstream` |

```sh
git clone https://github.com/p1tcode/GameSetupAdvisor.git
cd GameSetupAdvisor

# Build & install gsadvisor-desktop, gsadvisor, gsa-run, icons, and menu entry to ~/.local
python3 scripts/install_desktop.py

# Or run from checkout without installing
./scripts/dev.sh
```

Uninstall (keeps your profiles & snapshots):

```sh
python3 scripts/install_desktop.py --uninstall
```

---

## What It Does

- **Finds your games automatically:** Steam (Native, Flatpak, Snap, and non-Steam shortcuts — skipping Steam-hidden items & leftover installers), Lutris, Heroic (Epic, GOG, Amazon, Sideload), Faugus, Bottles, and itch.io.
- **Tells you what to fix — and why:** Runs 56 source-pinned checks across Proton, DXVK, VKD3D, GPU drivers, Wayland/HDR, and sysctls. Run **Assess all** to also surface host-wide recommendations for your **Global Tweaks Profile**.
- **Clean 4-tab game workspace:**
  - **Advice** — Prioritized `Current → Recommended` cards, top **Quick apply**, 1-click **Stage / Apply** + Undo, persistent **Ignore / Restore** for intentional overrides, and guided system-fix commands (copy or optional `pkexec`).
  - **Tweaks** — 83 allowlisted env vars (`data/knowledge/env_vars.toml`), dedicated **VKD3D Descriptor Heap** (`Auto | On | Off`), opt-in `custom_env`, and `game-performance` / `gamemoderun`. Unlocked even before assessing.
  - **Gamescope** — Quick On/Off switch right in the left rail (no Assess needed) + full resolution, Steam Deck preset, FSR/NIS, HDR, VRR, and `--mangoapp` controls.
  - **Diagnostics** — Hardware/Vulkan/sysctl overview, optional Proton log import, saved snapshots, and sanitized diagnostics export.
- **Cascading `gsa-run` profiles:** Global defaults (`~/.config/gamesetupadvisor/launch/global.json`) cascade into per-game overrides (`games/<id>.json`). Includes automatic `.bak`-safe setup for Lutris/Heroic/Faugus and guarded offline Steam `localconfig.vdf` patching.
- **Anti-cheat mod hygiene:** Flags leftover OptiScaler, ReShade, `fgmod`, `.asi`, or proxy DLLs next to EAC/BattlEye games with reversible **Quarantine**, **Disable**, and **Restore**.
- **Community, Protonfixes & Themes:** 1-click links to ProtonDB, PCGamingWiki, and `umu-protonfixes`, read-only local protonfix parsing, opt-in online lookups, and 5 Light/Dark/System themes.

---

## CLI Cheat Sheet

Builds headless without GTK (`cargo build --locked --no-default-features -p gsa-cli -p gsa-run`):

```sh
gsadvisor discover                                          # list installed games
gsadvisor analyze --all                                     # assess every game
gsadvisor profile set "GAME_KEY" --env PROTON_USE_NTSYNC=1  # edit a gsa-run profile
gsadvisor remediate "GAME_KEY" --quarantine                 # quarantine anti-cheat mod conflicts
gsadvisor debug-bundle                                      # export redacted bug-report bundle
gsa-run --dry-run --game "GAME_KEY" -- /bin/echo test       # preview resolved launch env
```

---

## Project Layout

| Path | What's inside |
| --- | --- |
| [`crates/gsa-core`](crates/gsa-core) | Shared models, `PrivatePath` redaction, version parsing, logging |
| [`crates/gsa-collect`](crates/gsa-collect) | Launcher providers, PE/ELF binary scan, Vulkan/host probes, mod hygiene |
| [`crates/gsa-advice`](crates/gsa-advice) | Declarative Rule DSL + setup check engine |
| [`crates/gsa-launch`](crates/gsa-launch) | `gsa-run` profile store, Gamescope config, tweak catalog |
| [`crates/gsa-workspace`](crates/gsa-workspace) | Session state machine, parallel batch assess, launch builder |
| [`crates/gsa-desktop`](crates/gsa-desktop) | GTK4 + libadwaita desktop app (`gsadvisor-desktop`) |
| [`crates/gsa-cli`](crates/gsa-cli) · [`crates/gsa-run`](crates/gsa-run) | Headless CLI (`gsadvisor`) and lightweight launch wrapper (`gsa-run`) |
| [`crates/gsa-snapshots`](crates/gsa-snapshots) · [`crates/gsa-storage`](crates/gsa-storage) | Local snapshot archive, diffs, and safe atomic file storage |
| [`data/knowledge/`](data/knowledge) | Canonical env var registry (`env_vars.toml`) and declarative rules (`rules/*.toml`) |
| [`packaging/`](packaging) · [`docs/`](docs) · [`scripts/`](scripts) | Flatpak/AUR/RPM/deb recipes, `mdBook` docs, install & CI helpers |

---

## Safety & Privacy

- **Read-only by default:** Discovery and assessment never modify game files and never execute game scripts or binaries.
- **Reversible writes:** Launcher and mod changes only happen on explicit action, with backups (`.gsa-orig.bak` / SHA-256 quarantine) and running-game guards.
- **Offline by default:** Zero telemetry, zero API keys. Online ProtonDB/Protonfixes lookups are strictly opt-in.
- **Redacted & locked down:** Personal paths are scrubbed from reports/bundles, dangerous env vars (`LD_PRELOAD`, `PATH`, `WINEPREFIX`, etc.) are hard-blocked, and every crate enforces `unsafe_code = "forbid"`.

---

## More Links & License

[User Guide](docs/SUMMARY.md) · [Rules Reference](docs/reference/rules.md) · [Tweaks Reference](docs/reference/tweaks.md) · [CLI Reference](docs/cli-reference.md) · [Architecture](docs/architecture.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

Licensed under [MIT](LICENSE). Independent project — not affiliated with Valve, Wine, Lutris, Heroic, Faugus, Bottles, itch.io, GOverlay, Linus Torvalds, or the Linux Foundation.
