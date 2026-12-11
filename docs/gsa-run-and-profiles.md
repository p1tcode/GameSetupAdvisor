# `gsa-run`, Cascading Profiles & Gamescope

`gsa-run` is a lightweight standalone launch wrapper (`crates/gsa-run`, depending only on `gsa-launch`) that applies your saved GameSetupAdvisor environment variables, system wrappers, and Gamescope configuration immediately before `exec`ing your game.

## Cascading Profile Hierarchy

Launch profiles are stored as JSON under `$XDG_CONFIG_HOME/gamesetupadvisor/launch/` (default `~/.config/gamesetupadvisor/launch/`):

1. **Global Profile (`global.json`)** — defaults applied to every game launched via `gsa-run`.
2. **Per-Game Profile (`games/<profile-id>.json`)** — overrides or selectively removes inherited global settings for one game (`unset` for env vars, `disable_wrappers` for wrappers, or `"Clear / Off"` for Gamescope options).
3. **Game Lookup Index (`index.json`)** — maps Steam App IDs, Lutris slugs/UUIDs, Heroic app names, Faugus IDs, and executable paths to `<profile-id>` so `gsa-run %command%` auto-matches the right game without requiring `--game`.

### Resolution Order

```
global.json  ──▶  games/<id>.json  ──▶  EffectiveGsaProfile  ──▶  execvp(wrappers + gamescope + game)
                   ├─ env overrides
                   ├─ custom_env (opt-in Tier 2)
                   ├─ unset (drops global keys)
                   ├─ wrappers / disable_wrappers
                   └─ gamescope overrides
```

## Two-Tier Environment Variable Safety + Hard-Deny List

- **Tier 1 (Curated Allowlist):** Allowlisted gaming, Proton, DXVK, VKD3D-Proton, Mesa, NVIDIA, MangoHud, and WSI variables defined in `data/knowledge/env_vars.toml`. Every Tier 1 variable is validated by a strict grammar (booleans, bounded integers, PCI `vendor:device` selectors, token allowlists, safe `DXVK_CONFIG`/`MANGOHUD_CONFIG` subsets, and `WINE_CPU_TOPOLOGY`). See [Tweak & Environment Variable Reference](reference/tweaks.md) for the complete list.
- **Tier 2 (`custom_env`, opt-in):** Allows custom engine variables and validated `WINEDLLOVERRIDES` entries when explicitly requested in a profile, with clear warnings surfaced in the UI and CLI.
- **Hard-Denied Variables:** Regardless of Tier 1 or Tier 2, `gsa-run` **never** permits dynamic linker injection, shell startup hooks, or runtime root overrides:
  - `LD_*` (`LD_PRELOAD`, `LD_LIBRARY_PATH`, `LD_AUDIT`, etc.)
  - `BASH_FUNC_*`, `PYTHON*`, `PERL*`, `RUBY*`, `NODE_*`, `JAVA_TOOL_OPTIONS`, `_JAVA_OPTIONS`
  - `PATH`, `IFS`, `BASH_ENV`, `ENV`, `SHELL`, `HOME`, `USER`, `TMPDIR`, `XDG_*`
  - `WINEPREFIX`, `PROTONPATH`, `STEAM_COMPAT_DATA_PATH`, `STEAM_COMPAT_CLIENT_INSTALL_PATH`
  - `GTK_MODULES`, `GTK_PATH`, `GIO_EXTRA_MODULES`, `QT_PLUGIN_PATH`, `GSA_DISABLE`

## Fail-Open Execution & Emergency Bypass

- **Default fail-open mode:** During normal game launches, if `index.json` or a profile JSON file is missing, unreadable, or has an unexpected field, `gsa-run` logs a warning to `stderr`, skips the broken layer, and **still launches the game** so a config issue never bricks a launch.
- **Strict / preview mode (`--dry-run` or `--strict`):** Fails closed with non-zero exit status on any config, schema, or validation error.
- **Emergency bypass (`GSA_DISABLE=1`):** Immediately skips all profile loading, wrappers, and Gamescope and `exec`s `<command>` directly.

## Gamescope Integration

Configure Gamescope globally or per game in the Desktop **Gamescope** tab or via `gsadvisor profile set --gamescope-*`:

- **Display & scaling:** Output (`-W`/`-H`) and nested render (`-w`/`-h`) resolutions (including monitor auto-detection in the Desktop app and Steam Deck `1280×800`), window mode (`fullscreen`, `borderless`, `windowed`), filter (`off`, `fsr`, `nis`, `linear`, `nearest`, `pixel`, `sgsr`), FSR sharpness (`0..=20`), scaler (`auto`, `integer`, `fit`, `fill`, `stretch`).
- **Refresh, VRR & HDR:** Foreground (`-r`) and unfocused (`-o`) refresh rates, `--framerate-limit`, `--hdr-enabled`, `--adaptive-sync`, `--immediate-flips`.
- **Overlay & session flags:** `--mangoapp`, `--backend`, `--force-grab-cursor`, `-g` (grab keyboard), `--expose-wayland`, `-e` (Steam integration), `--rt`, `--prefer-vk-device`, orientation, and DRM mode.

`gsa-run` prevents double-wrapping if `gamescope` or `gamemoderun` is already present in the launcher command and emits a launch receipt to `$XDG_CONFIG_HOME/gamesetupadvisor/launch/receipts/` for the optional **Launch Splash** (`--launch-splash`).
