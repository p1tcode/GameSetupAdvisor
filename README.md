# GameSetupAdvisor

Inspect your Linux® game setups, detect broken flags and anti-cheat mod conflicts, and manage global and per-game launch profiles through `gsa-run`.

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

## Installation

### AppImage

Download the latest `.AppImage` and `.sha256` from [GitHub Releases](https://github.com/p1tcode/GameSetupAdvisor/releases):

```sh
sha256sum -c GameSetupAdvisor-*-linux-x86_64.AppImage.sha256
chmod +x GameSetupAdvisor-*-linux-x86_64.AppImage
./GameSetupAdvisor-*-linux-x86_64.AppImage
```

> When you save a profile, GSA installs `~/.local/bin/gsa-run` so your games continue using your profiles after the AppImage is closed.

### Build from Source

Requires **Rust 1.92+**, a C compiler, `pkg-config`, **GTK 4.14+**, and **libadwaita 1.5+**.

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

- **Automatic game discovery:** Steam (Native, Flatpak, Snap, and non-Steam shortcuts — skipping Steam-hidden items & leftover installers), Lutris, Heroic (Epic, GOG, Amazon, Sideload), Faugus, Bottles, itch.io, and standalone `umu-launcher` configs across **Grid, Compact Grid, and List** library views (with mini landscape banners).
- **Source-pinned setup checks:** Runs 82 checks across Proton/umu, DXVK, VKD3D-Proton, GPU drivers & kernel modules (ReBAR/PCIe link width, NVIDIA modeset/VRAM, AMD DPM & X3D V-Cache mode), Wayland/HDR/Gamescope, Flatpak sandbox overrides, prefix integrity, disk/memory/swap/ZRAM health, and sysctls, explaining each finding and its source. Run **Assess all** to also surface host-wide recommendations for your **Global Tweaks Profile**.
- **4-tab game workspace:**
  - **Advice** — Prioritized `Current → Recommended` cards highlighting external config overlaps (such as GOverlay, launcher, or protonfix sources), separate **Recommended Manual Changes**, top **Quick apply**, direct **Stage / Apply** + Undo (including GSA-managed Gamescope fixes), persistent **Ignore / Restore**, bounded `MangoHud.conf` / GOverlay `bgmod.conf` `fps_limit` conflict cleanup, and guided system-fix commands (copy or optional `pkexec`).
  - **Tweaks** — 106 allowlisted env vars (117 tracked in `data/knowledge/env_vars.toml`), upscaler version pins (`PROTON_DLSS_UPGRADE`, `PROTON_FSR4_UPGRADE`, `PROTON_XESS_UPGRADE`, `PROTON_MLFG_UPGRADE`), validated freeform + preset inputs (`DXVK_CONFIG`, `MANGOHUD_CONFIG`, `WINE_CPU_TOPOLOGY`), dedicated **VKD3D Descriptor Heap** (`Auto | On | Off`), opt-in `custom_env`, and `game-performance` / `gamemoderun`. Unlocked even before assessing.
  - **Gamescope** — Quick On/Off switch right in the left rail (no Assess needed) + full resolution, Steam Deck preset, output selection (`-O` / `--prefer-output`), `--sharpness`, FSR/NIS/SGSR filters, double-upscaling detection against in-game DLSS/FSR/XeSS, HDR, VRR, and `--mangoapp` controls.
  - **Diagnostics** — Hardware/Vulkan/ReBAR/PCIe/kernel module/memory & swap/ZRAM/disk/Flatpak override/prefix integrity/sysctl overview, optional Proton log import, saved snapshots, and sanitized diagnostics export.
- **Cascading `gsa-run` profiles:** Global defaults (`~/.config/gamesetupadvisor/launch/global.json`) cascade into per-game overrides (`games/<id>.json`). Includes automatic `.bak`-safe setup for Lutris/Heroic/Faugus and guarded offline Steam `localconfig.vdf` patching.
- **Anti-cheat mod hygiene:** Flags leftover OptiScaler, ReShade, `fgmod`, `.asi`, or proxy DLLs next to EAC/BattlEye games with reversible **Quarantine**, **Disable**, and **Restore**.
- **Community, Protonfixes & Themes:** 1-click links to ProtonDB, PCGamingWiki, and `umu-protonfixes`, read-only local protonfix parsing, opt-in online lookups, and 5 Light/Dark/System themes.

---

## CLI Usage

Builds headless without GTK (`cargo build --locked --no-default-features -p gsa-cli -p gsa-run`):

```sh
gsadvisor discover                                            # list installed games
gsadvisor analyze --all                                       # assess every game
gsadvisor profile set "GAME_KEY" --env PROTON_USE_NTSYNC=1    # edit a gsa-run profile
gsadvisor profile enable-steam-all --dry-run                  # preview bulk Steam gsa-run setup
gsadvisor profile clean-fps-conflict "GAME_KEY" --dry-run     # preview fps_limit config cleanup
gsadvisor rules list                                          # list ignored advice rules
gsadvisor system-fix --list                                   # list host sysctl/rlimit fixes
gsadvisor remediate "GAME_KEY" --quarantine                   # quarantine anti-cheat mod conflicts
gsadvisor debug-bundle                                        # export redacted bug-report bundle
gsa-run --dry-run --game "GAME_KEY" -- /bin/echo test         # preview resolved launch env
```

---

## Safety & Privacy

- **Read-only by default:** Discovery and assessment never modify game files and never execute game scripts or binaries.
- **Reversible writes:** Launcher and mod changes only happen on explicit action, with backups (`.gsa-orig.bak` / SHA-256 quarantine) and running-game guards.
- **Offline by default:** Zero telemetry, zero API keys. Online ProtonDB/Protonfixes lookups are strictly opt-in.
- **Redacted & locked down:** Personal paths are scrubbed from reports/bundles, dangerous env vars (`LD_PRELOAD`, `PATH`, `WINEPREFIX`, etc.) are hard-blocked, and every crate enforces `unsafe_code = "forbid"`.

---

## More Links & License

[User Guide](docs/README.md) · [Installation](docs/installation.md) · [Rules Reference](docs/reference/rules.md) · [Tweaks Reference](docs/reference/tweaks.md) · [CLI Reference](docs/cli-reference.md) · [Architecture](docs/architecture.md) · [Roadmap](ROADMAP.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

Licensed under [MIT](LICENSE). Independent project — not affiliated with Valve, Wine, Lutris, Heroic, Faugus, Bottles, itch.io, GOverlay, Linus Torvalds, or the Linux Foundation.
