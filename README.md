# GameSetupAdvisor

A visual setup advisor for Linux® games, built with Rust, GTK4 and libadwaita.

GameSetupAdvisor is being built to answer **what is configured, what is worth
changing, and why** for an individual game. The goal is a modern desktop workspace
covering game, launcher, runner, graphics, system and display settings, with advice
based on sources and evidence from the installed setup.
Assessments collect configuration and system clues, then match them with technical
documentation and known issues to explain useful changes. Diagnostic runs,
gameplay captures and performance measurements are not required for guidance.

Settings and recommendations should be understandable at a glance: clear
categories, current and suggested values side by side, visible status, and
relationships between settings. Explanations and sources open on demand.

**Development preview.** Assess opens the game workspace. The left side lists the
**Recommended changes**, one short row each; select one to see it on the right:
the current and recommended values, why it matters, and where to change it. After
saving an edit, choose **Recheck this change** to see the newly collected value and
its source. **Already good** lists settings that already follow a reviewed default.
For example, leaving a verified Proton runner in charge of the renderer and thread
synchronization usually needs no launch options. **Inspect** opens the technical
views: **Diagnostics**, the searchable **Settings** inventory, and **Evidence** with
component checks and collection gaps.
Nineteen reviewed rules cover specific settings and combinations. For example,
GSA can flag Cyberpunk 2077’s saved stock DLSS multiplier when it exceeds the
identified GPU’s support. For native Lutris, GSA matches a saved Wine or Proton
selection to installed files. It can flag a stale GPU selector or explain when
an explicit WineD3D override conflicts with the DXVK choice. These checks work
for unfamiliar games with the same setup.
[Reviewed advice](docs/advice-review.md)

## What works today

- **Game library:** each cover card has a color-coded launcher tag. The filters
  beneath the search box show how many titles match on each launcher as you type.
  Select a launcher to browse its matches. **All launchers** keeps your search.
  **Has suggested changes** shows games with reviewed edits in their latest result.
  **Assess all** assesses every available game in turn, with live progress and **Stop**.
  Cards show the capture date and distinguish this session from saved history.
  GSA discovers games from Steam, Lutris, Faugus, and Heroic across all four Heroic
  stores (Epic/Legendary, GOG, Amazon/Nile, and Sideloaded apps) for both native and
  Flatpak installs, and reads artwork from local Steam, Lutris, Faugus, and Heroic
  caches. Games without a cover get an initials tile. Prominent **Global Tweaks Profile**
  and **Global Gamescope Config** shortcuts sit right on the library masthead, alongside
  a dismissible getting-started guide.
- **Game workspace:** a two-pane view on wide windows and a single list on narrow
  ones (with responsive detail sheets). The left pane shows the **gsa-run status strip**
  (with one-click **Disable gsa-run…** and **Restore .bak** rollback on Lutris, Heroic,
  and Faugus), a 1-click **Gamescope** quick toggle card, **Quick apply**, and
  **Recommended changes**. The right pane switches between **Details** (current vs.
  recommended values, priority, scope, conditions, undo steps, and sources with **Copy all**),
  **Tweaks**, and **Gamescope**.
- **Tweaks, Gamescope & `gsa-run` launch profiles:**
  - **Global Profile** (**Global Tweaks Profile** / **Global Gamescope Config**) lets you
    configure shared baseline defaults in `$XDG_CONFIG_HOME/gamesetupadvisor/launch/global.json`
    (default `~/.config/gamesetupadvisor/launch/global.json`) and preview the optional
    launch summary popup (`gsadvisor-desktop --launch-splash`).
  - **Tweaks** provides a categorized catalog of **76 allowlisted environment variables**
    and **2 system wrappers** (`game-performance`, `gamemoderun`) with **Active**,
    **Compatible** (hardware/API relevance folding), and **All** filters. Unsafe keys
    such as `LD_PRELOAD`, `PATH`, `WINEDLLOVERRIDES`, and `WINEPREFIX` are never permitted.
    Per-game profiles (`games/<game_key>.json`) inherit Global defaults automatically and
    can override or `unset` individual settings without duplicating Global.
  - **Gamescope** offers a dedicated **Gamescope** tab (both globally and per-game) for
    typed resolution, upscaling/filter, window mode, HDR, VRR, and cursor options, plus
    the **Gamescope** quick toggle card on each native game workspace.
  - **Apply, Review & Apply…, & Manage…:** on **Global Profile** or when `gsa-run` is
    already active for a game, **Apply** saves staged tweaks directly. On a per-game
    workspace where `gsa-run` is not yet active, **Review & Apply…** (and **Apply to GSA Profile…**
    under **Quick apply → GSA Profile**) shows a pre-save summary and, for **Lutris, Heroic,
    and Faugus**, offers an opt-in switch to enable `gsa-run` automatically (per-game by
    default, or global all-games for Lutris & Heroic, saving a `.bak` backup). For **Steam**,
    add `gsa-run %command%` once manually (composable right after GOverlay's `bgmod`).
    `gsa-run` resolves the launched game via `index.json` using launcher environment variables
    or executable/install paths. **Manage…** lets you inspect, toggle (`Profile enabled`),
    remove individual env/unset/wrapper/Gamescope entries, or delete saved profiles.
    **Disable gsa-run…** removes `gsa-run` from Lutris, Heroic, or Faugus (saving a `.bak`
    backup while keeping your GSA profiles intact), and **Restore .bak** atomically restores
    the saved launcher backup.
- **Graphics checks:** selected GOverlay profiles and Steam overrides; low-latency
  request recognition; installed DXVK/VKD3D/NVAPI file identity; GPU inventory and
  selectors; renderer, shader-cache and Vulkan driver-filter configuration.
  Runner metadata, exact installed-file matches and historical log statements are
  separate evidence. None establishes the renderer or files used during gameplay.
  `VKD3D_CONFIG` explains descriptor handling and upload-memory overrides separately;
  an old upload-heap report does not label `descriptor_heap` as broken.
- **Launch configuration:** literal Proton switches, alias precedence for a
  verified runner, and misplaced assignments. Faugus, Lutris and Heroic cards
  explain saved source order and tool checkboxes. Wrapper file checks distinguish
  explicit paths from unverified command-location candidates.
- **CPU policy checks:** GameMode, ananicy-cpp, `game-performance`, falcond and
  power-profile configuration. Conditional overlap advice requires matching saved
  policies and relevant launch requests. An idle daemon or two installed tools
  does not establish a conflict. GOverlay's GameMode checkbox is compared with the
  actual Steam `gamemoderun` entry.
- **Local history:** explicitly save the displayed assessment, reopen it after
  restarting GSA, and visually compare two saved setups. Configuration, inspected
  files, system context, collection coverage and recorded advice remain distinct.
  Interrupted attempts can be saved with advice withheld. Nothing is saved automatically.
  Individual saved copies can be removed after confirmation.
- **Recovery and accessibility:** earlier usable results survive failed retries.
  Keyboard navigation, named controls, quiet elapsed-time updates and narrow windows
  are supported. **Appearance** offers System/Light/Dark mode and five color
  palettes. Host-Wayland recovery/keyboard and actual screen-reader acceptance still
  need testing.
- **CLI:** the same assessment core, text/JSON output, immutable snapshots and
  offline comparison. Draft previews are explicit and do not approve a change.

Saved frame-limit settings remain available for misconfiguration guidance. The
FPS goal selector and dedicated frame-limit overview are temporarily hidden;
use tools such as MangoHud for FPS monitoring. GSA does not request benchmarks,
measure gains or use personal impressions to rank advice.

## Run directly from the repository

Build and run directly from source in a Linux graphical session—no prior install
required. You need:

- Git, plus Rust managed by rustup. The repository pins Rust **1.99.1**.
- A C toolchain and `pkg-config`.
- GTK **4.14+** and libadwaita **1.5+** development libraries from your distribution.

```sh
git clone https://github.com/p1tcode/GameSetupAdvisor.git
cd GameSetupAdvisor
pkg-config --modversion gtk4 libadwaita-1
```

Launch the desktop app directly from the checkout:

```sh
./scripts/dev.sh
```

`./scripts/dev.sh` builds both `gsadvisor-desktop` and `gsa-run`, prepends
`target/debug` to `PATH` for the session so `gsa-run` is immediately available,
and starts `gsadvisor-desktop`. When `gsa-run` is not on `PATH` or in
`~/.local/bin`, GSA also resolves the sibling `gsa-run` binary next to
`gsadvisor-desktop` automatically when generating Steam/Lutris/Heroic/Faugus
commands. You can also run the CLI or `gsa-run` wrapper directly from the repo:

```sh
./scripts/dev.sh cli discover
./scripts/dev.sh cli analyze "GAME_KEY"
./scripts/dev.sh gsa-run --help
./scripts/dev.sh gsa-run --dry-run -- /bin/echo test
```

Run as a normal user. Stop the game, select a discovered installation, and choose
**Assess**. The app reads the supported parts of its setup and displays the
available results. Missing evidence and unsupported checks remain explicit.

Select a row under **Recommended changes** and compare **Current** with the
arrow-marked **Recommended** value on the right (on narrow windows the row opens
it as a sheet). For assignments such as `PROTON_VKD3D_LOWLATENCY=1`, the value
after the equals sign is emphasized when a change is suggested. Red marks an
established problem, amber a change to consider, and green a reviewed **Keep** or
an optional cleanup. Gray marks unranked findings, including **No recommendation
yet**. **Before you change & undo** and **Technical evidence & sources** expand
under each item. Related checks for one variable share an item.

**Unset in launch settings** means GSA read the selected configuration and found
no explicit override. **Already good** explains when upstream guidance supports
leaving it that way. **No matching recommendation** explains the coverage for that
installation. A **Partial result** names what GSA could verify and a remaining
gap. For example, it can identify the installed Proton build while the game's
active renderer remains unknown. A clean result shows no status bar at all;
otherwise a compact bar shows the outcome, and its **Details** button opens the
guard status, attempt timing and full assessment summary.

Steam accepts `NAME=value %command%` or `NAME=value wrapper %command%`; `env` is
not required. With `gsa-run %command%` in Steam Launch Options (or after enabling
`gsa-run` on Lutris, Heroic, or Faugus), you can apply recommendations directly
from the **Tweaks** tab or **Quick apply → GSA Profile**, or copy launcher-specific
values from **Quick apply**. Supported overlaps show each assignment and
established precedence. Per-game and unselected global profiles remain separate;
global values are not merged into per-game values unless `gsa-run` cascades an
enabled Global profile. Disabled Tweaks do not silently become active settings.

If a game's entire Steam launch option is `mangohud`, Steam passes it to the game
as an argument. When you meant to start MangoHud, the workspace shows the exact edit
to `mangohud %command%`. GSA also recognizes misplaced GameMode and Gamescope
commands and the separate `--mangoapp` option for a Gamescope overlay.

The **More** menu (**⋯**) holds **Save assessment**, **Saved assessments** and
**Collection details**. Open **Saved assessments** in the library for all games, or
in a game for its own captures. Select **Remove** beside a capture and confirm, or
select two captures for the same installation and choose **Compare selected**.
Saved results retain their capture times and findings.

Optional, Steam games only: **More → Import Proton log…** explains how to capture
a log (add `PROTON_LOG=1` to the launch options, start the game once, then remove
it) and offers a detected `~/steam-<appid>.log` or a file you choose. The log adds
historical context only; it never creates or changes recommendations. The importer
streams the full file with bounded memory and a two-minute budget, validates the
App ID, and rejects changing or mixed-session files. Only recognized, redacted
evidence is retained: component labels, DLL-load names, Reflex/waitable
observations and limitations. Missing messages stay inconclusive. Assess/Retry
does not reopen the log. CLI equivalent:
`gsadvisor analyze GAME_KEY --session-log /absolute/path/to/log`.

Evidence views support cross-paragraph selection, **Ctrl+A → Ctrl+C** while the
text area is focused, and **Copy all**. If a retry fails, open **Details** and copy
the **Assessment details**, or save that interrupted attempt before retrying again.

The quick launcher builds and opens the app without running the full test suite.
See [development setup](docs/development.md) for tooling and validation details.

## Install in your application menu

From the checkout, build and install release binaries (`gsadvisor-desktop` and `gsa-run`)
for your user:

```sh
python3 scripts/install_desktop.py
```

Open **GameSetupAdvisor** from your application menu. The installer copies
`gsadvisor-desktop` and `gsa-run` to `~/.local/bin`, adds a desktop entry under
`$XDG_DATA_HOME/applications` (normally `~/.local/share/applications`) plus the app
icon and metadata, and writes session `PATH` drop-ins (`environment.d` and
`plasma-workspace/env`, unless `--no-path` is passed) so launchers find `gsa-run`
automatically. It needs no root privileges. Rerun it after updating the source to
replace the installed build.

To remove the installed app while keeping saved registrations, launch profiles, and snapshots:

```sh
python3 scripts/install_desktop.py --uninstall
```

For a local Linux release archive containing `gsadvisor-desktop`, `gsadvisor`, `gsa-run`,
checksums, and dependency notices, run `python3 scripts/package_release.py`. Output goes to
`target/dist/`. The archive includes installation instructions and the binaries'
runtime library requirements. GTK/libadwaita and system libraries are not bundled;
a build from a newer distribution may not run on an older one. No release is
published or installed by this command.

## Use the CLI

The CLI (`gsadvisor`) and launch wrapper (`gsa-run`) share the core without GTK or libadwaita:

```sh
cargo build --locked --bin gsadvisor --bin gsa-run
./target/debug/gsadvisor discover
./target/debug/gsadvisor analyze "GAME_KEY"
```

Replace `GAME_KEY` with the exact key printed by `discover`, not a path or Steam
App ID. Stop the selected game before assessment.

Add `--json` to `analyze` for structured output or `--preview-advice` to inspect
unapproved proposals for review. Previewing a proposal does not approve it.
Exit status `3` means partial coverage, `4` blocked, and `5` aborted.

Manage cascading `gsa-run` profiles and opt-in launcher wrappers from the CLI with
`gsadvisor profile`:

```sh
./target/debug/gsadvisor profile path
./target/debug/gsadvisor profile show "GAME_KEY" --resolved
./target/debug/gsadvisor profile set "GAME_KEY" --env PROTON_VKD3D_LOWLATENCY=1 --wrapper gamemoderun
./target/debug/gsadvisor profile clear "GAME_KEY" --env PROTON_VKD3D_LOWLATENCY
./target/debug/gsadvisor profile enable-launcher "GAME_KEY"
./target/debug/gsadvisor profile disable-launcher "GAME_KEY"
./target/debug/gsadvisor profile restore-launcher "GAME_KEY"
```

Preview or run `gsa-run` directly:

```sh
./target/debug/gsa-run --dry-run --game "GAME_KEY" -- /path/to/game
./target/debug/gsa-run --global-only -- /path/to/game
./target/debug/gsadvisor --help
./target/debug/gsadvisor analyze --help
./target/debug/gsadvisor profile --help
./target/debug/gsadvisor snapshot --help
```

## Data and settings

Assessment and settings inspection in GameSetupAdvisor are strictly read-only.
Collection runs without elevated privileges, uses bounded reads, and never executes
inspected game files.

Profile and launcher writes happen **only** when you explicitly choose **Apply**,
**Review & Apply…**, **Manage…**, **Disable gsa-run…**, or **Restore .bak** (or
the equivalent `gsadvisor profile` commands). Launch profiles are stored in
`$XDG_CONFIG_HOME/gamesetupadvisor/launch/` (`global.json` and `games/<key>.json`)
under a strict 76-variable allowlist, 2 system wrappers, and typed Gamescope options.
Opt-in launcher wiring for **Lutris**, **Heroic**, and **Faugus** uses `O_NOFOLLOW`
symlink rejection, `flock` directory locking, atomic replacement, and `.bak` backups
(which can be reverted with **Disable gsa-run…** or **Restore .bak**); Steam remains
manual (`gsa-run %command%`). The app can also save its own registrations, collection
preferences, and immutable assessment snapshots locally.

The current application makes no network requests, sends no telemetry and needs
no LLM or API key. Static evidence does not prove runtime behavior or performance.
Process detection cannot guarantee zero overlap with game startup or anti-cheat safety.

## Development and project direction

- [Plan](PLAN.md): the visual UI milestone, scope and next work.
- [Contributing](CONTRIBUTING.md): how to make focused changes.
- [Development](docs/development.md): prerequisites, commands and checks.
- [Architecture](docs/architecture.md): where the existing code lives.
- [Sources](docs/sources.md) and [advice review](docs/advice-review.md): evidence
  behind the published and draft checks.

Older planning and research are recoverable through the [archive](docs/archive.md).

## License and affiliation

[MIT](LICENSE). GameSetupAdvisor is independent and is not affiliated with,
endorsed by or sponsored by Valve (Steam, Proton), the Wine project, Lutris,
Heroic Games Launcher, Faugus Launcher, GOverlay, Linus Torvalds or the Linux
Foundation. Product names describe supported software and belong to their owners.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
