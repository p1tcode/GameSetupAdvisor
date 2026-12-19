# GameSetupAdvisor

GameSetupAdvisor is a Linux desktop application (**GTK4** + **libadwaita**) and CLI (`gsadvisor`) that inspects your installed games, explains active configuration layers and conflicts, and manages opt-in cascading launch profiles through `gsa-run`.

## Core Capabilities

- **Multi-launcher discovery:** Auto-discovers games across **Steam** (Native, Flatpak, Snap, and non-Steam `shortcuts.vdf`), **Lutris** (Native & Flatpak), **Heroic** (Epic/Legendary, GOG, Amazon/Nile, Sideload — Native & Flatpak), **Faugus** (Native & Flatpak), **Bottles** (Native & Flatpak), **itch.io**, and standalone **`umu-launcher`** TOML configs.
- **Read-only setup assessment:** Evaluates saved launcher configs, Proton/Wine flags, DXVK / VKD3D-Proton / NVAPI components, GPU & Vulkan ICD inventory, host sysctls (`vm.max_map_count`, `split_lock_mitigate`, `RLIMIT_NOFILE`), filesystems, CPU/power controllers (`game-performance`, `gamemoderun`, `ananicy-cpp`, `falcond`, `sched_ext`), and anti-cheat mod hygiene without modifying game files or running scanned binaries.
- **Unified 4-tab desktop workspace:** Switch between **Grid**, **Compact Grid**, and **List** library views (with mini landscape banners) and browse **Advice**, **Tweaks**, **Gamescope**, and **Diagnostics & Evidence** for any game — including immediate Tweaks and Gamescope editing before running an assessment.
- **Cascading `gsa-run` profiles:** Maintain shared global defaults (`global.json`) and per-game overrides (`games/<id>.json`), including environment variables, system wrappers, Gamescope configuration, and reversible launcher integration (with immutable `.gsa-orig.bak` backups).
- **Offline by default:** Zero telemetry, zero background uploads, and strictly opt-in online lookups for ProtonDB and upstream `umu-protonfixes`.

## Screenshots

| Game Library (Dark) | Advice & Quick Apply |
| --- | --- |
| ![Game library view across Steam, Lutris, Heroic, and Faugus](images/library-dark.png) | ![Advice tab with prioritized cards and Quick Apply](images/workspace-dark.png) |
| **Tweaks & VKD3D Controls** | **Gamescope Compositor** |
| ![Categorized Tweaks tab with VKD3D Descriptor Heap control](images/tweaks-dark.png) | ![Gamescope compositor configuration and live preview](images/gamescope-dark.png) |

*Also available in Light mode ([Game Library Light](images/library-light.png)) with 5 built-in color palettes.*

## Read-Only Inspection vs Opt-In Writes

GameSetupAdvisor strictly separates **assessment** from **configuration changes**:

1. **Discovery and assessment (`discover`, `analyze`, Desktop Assess)** are **read-only**. They never modify game directories, launcher configurations, or system files, and they never execute inspected game binaries or Python scripts.
2. **Configuration writes happen only when you explicitly apply or confirm them:**
   - Saving a launch profile writes only to GameSetupAdvisor's own config directory (`$XDG_CONFIG_HOME/gamesetupadvisor/launch/`).
   - Enabling `gsa-run` in a launcher updates that launcher's config only when confirmed, guarded by `flock`, `O_NOFOLLOW`, running-process checks, and backups (`.gsa-orig.bak`).
   - Anti-cheat mod remediation (`quarantine`, `disable`, `restore`) runs only when you explicitly trigger it while the game is stopped, with SHA-256 verification on restore.

## Quick Links

- [Installation](installation.md) — Portable AppImage and building from source
- [Supported Launchers](launchers.md) — Native, Flatpak, Snap, and offline Steam `localconfig.vdf` automation
- [gsa-run, Profiles & Gamescope](gsa-run-and-profiles.md) — Cascading profiles, allowlists, and `custom_env`
- [CLI Reference](cli-reference.md) — Complete `gsadvisor` and `gsa-run` command guide
- [Privacy, Safety & Security](privacy-and-security.md) — Read-only defaults, path redaction, and launcher guards
- [Rule & Check Reference](reference/rules.md) — Auto-generated list of all active rules and probes
- [Tweak & Environment Variable Reference](reference/tweaks.md) — Auto-generated list of all tracked variables
