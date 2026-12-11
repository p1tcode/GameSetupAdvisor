# Supported Launchers

GameSetupAdvisor discovers games through a pluggable `LauncherProvider` architecture (`crates/gsa-collect/src/providers/`). Each launcher installation kind (Native, Flatpak, Snap) is tracked as a separate integration policy that you can inspect or toggle with `gsadvisor integrations`.

## Supported Platforms

| Launcher | Variants Supported | Discovery & Config Read | `gsa-run` Setup |
| --- | --- | --- | --- |
| **Steam** | Native, Flatpak, Snap, Non-Steam `shortcuts.vdf` | `libraryfolders.vdf`, `appmanifest_*.acf`, `loginusers.vdf`, `localconfig.vdf`, `shortcuts.vdf`, `appinfo.vdf` | Guarded offline `localconfig.vdf` patching + manual `gsa-run %command%` copy helper |
| **Lutris** | Native, Flatpak | `pga.db` (read-only + WAL fallback) and `games/*.yml` | Automatic YAML patching (`prefix_command` / `command_wrapper`) with `.gsa-orig.bak` + ring backups |
| **Heroic** | Native, Flatpak (Epic/Legendary, GOG, Amazon/Nile, Sideload) | Store install manifests + `GamesConfig/<id>.json` + `config.json` | Automatic JSON `wrapperOptions` patching preserving key order & defaults |
| **Faugus** | Native, Flatpak | `games.json`, `envar.json`, `config.ini` | Automatic JSON launch-option patching using token spans |
| **Bottles** | Native, Flatpak | Bottle `bottle.yml` / external programs | Read-only discovery, config collection, and launch setup guidance |
| **itch.io** | Native | Local `butler.db` / install metadata | Read-only discovery and configuration inspection |

## Guarded Offline Steam `localconfig.vdf` Automation

Historically, Steam users had to paste `gsa-run %command%` manually into every game's **Launch Options** dialog because Steam overwrites `localconfig.vdf` while running. GameSetupAdvisor supports **guarded offline patching** of `localconfig.vdf` (and non-Steam `shortcuts.vdf`):

1. **Process safety gate:** Verifies via `/proc` (`RunningGameCheck`) that `steam` and `steamwebhelper` are **not** running before touching any Steam config. If Steam is running, writes fail closed and you are prompted to close Steam or copy `gsa-run %command%` manually.
2. **Directory lock:** Acquires an exclusive `flock` on `userdata/<uid>/config/`.
3. **Immutable first backup:** Creates `localconfig.vdf.gsa-orig.bak` using create-only semantics (`NOREPLACE`), plus ring-rotated backups before each edit.
4. **Structure-preserving VDF edit:** Patches only the target app's `LaunchOptions`, preserving unrelated keys, formatting, and comments.
5. **Round-trip validation:** Re-parses the patched output with GSA's VDF parser before atomic replacement.

Use `gsadvisor profile enable-launcher <GAME_KEY> --dry-run` to preview any launcher modification without writing to disk.

## Integration Policies

To view or restrict which launcher instances GameSetupAdvisor reads:

```sh
gsadvisor integrations
gsadvisor integrations steam-flatpak disabled
gsadvisor integrations lutris-native auto
```

- `auto` (default): reads the instance if present; quietly skips absent installations.
- `enabled`: requires the instance and reports an error if missing.
- `disabled`: never opens or scans the instance.

## Flatpak Sandbox Bridge

When running inside Flatpak (`/.flatpak-info` present), GameSetupAdvisor honors `GSA_CONFIG_DIR` and accounts for host vs sandbox wrapper paths (such as `game-performance` or `gamemoderun`) so host-side `gsa-run` launches resolve the exact same launch profiles created in the desktop UI.
