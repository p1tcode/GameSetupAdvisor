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

**Development preview.** Assess opens the newest attempt on **Advice**.
Each matching change shows the current value, suggested setting, reason and edit
location. The game header shows the identified platform, such as **Lutris · Windows
via Wine**. **How to change** opens the instructions and undo. After saving an edit,
choose **Recheck this change** to see the newly collected value and its source.
**Settings to keep**
explains when the game's existing setup already follows a reviewed default. For
example, leaving a verified Proton runner in charge of the renderer and thread
synchronization usually needs no launch options. **Settings** contains the searchable
inventory. **Evidence** contains component checks and collection gaps.
Nineteen reviewed rules cover specific settings and combinations. For example,
GSA can flag Cyberpunk 2077’s saved stock DLSS multiplier when it exceeds the
identified GPU’s support. For native Lutris, GSA matches a saved Wine or Proton
selection to installed files. It can flag a stale GPU selector or explain when
an explicit WineD3D override conflicts with the DXVK choice. These checks work
for unfamiliar games with the same setup.
[Reviewed advice](docs/advice-review.md)

## What works today

- **Game library** — each cover card has a color-coded launcher tag. The filters
  beneath the search box show how many titles match on each launcher as you type.
  Select a launcher to browse its matches. **All launchers** keeps your search.
  **Has suggested changes** shows games with reviewed edits in their latest result.
  Cards show the capture date and distinguish this session from saved history.
  **Manual profiles** shows saved profiles when available. GSA reads artwork from
  local Steam, Lutris, Faugus and Heroic/Epic caches. Games without a cover get an initials tile.
  Each card opens its own installation. **Manage profiles** adds, edits and removes saved inputs.
- **Visual settings:** exact assignments such as `PROTON_VKD3D_LOWLATENCY=1`,
  source, labeled verdict and a short explanation. Search and category/status/priority
  filters help focus the results. Conditions, manual changes, undo and sources open
  in **More info**, with full-text selection and **Copy all**.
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
  Keyboard navigation, named controls, quiet elapsed-time updates, narrow windows
  and System/Light/Dark themes are supported. Host-Wayland recovery/keyboard and
  actual screen-reader acceptance still need testing.
- **CLI:** the same assessment core, text/JSON output, immutable snapshots and
  offline comparison. Draft previews are explicit and do not approve a change.

Saved frame-limit settings remain available for misconfiguration guidance. The
FPS goal selector and dedicated frame-limit overview are temporarily hidden;
use tools such as MangoHud for FPS monitoring. GSA does not request benchmarks,
measure gains or use personal impressions to rank advice.

## Run the desktop preview

Build from source in a Linux graphical session. You need:

- Git, plus Rust managed by rustup. The repository pins Rust **1.99.1**.
- A C toolchain and `pkg-config`.
- GTK **4.14+** and libadwaita **1.5+** development libraries from your distribution.

```sh
git clone https://github.com/p1tcode/GameSetupAdvisor.git
cd GameSetupAdvisor
pkg-config --modversion gtk4 libadwaita-1
```

Launch the app from the checkout:

```sh
./scripts/dev.sh
```

Run as a normal user. Stop the game, select a discovered installation, and choose
**Assess**. The app reads the supported parts of its setup and displays the
available results. Missing evidence and unsupported checks remain explicit.

On **Advice**, compare **Current** with the arrow-marked **Recommended** value.
For assignments such as `PROTON_VKD3D_LOWLATENCY=1`, the value after the equals
sign is emphasized when a change is suggested. The suggested edit uses your
desktop accent color. Red marks an established problem, amber a change to consider,
and green a reviewed **Keep** or an optional cleanup. Gray marks unranked findings,
including **No recommendation yet**. Open the card for conditions, instructions,
undo and sources. Related checks for one variable share a card.

**Unset in launch settings** means GSA read the selected configuration and found
no explicit override. A green **Why keep it** card explains when upstream guidance
supports leaving it that way. **No matching recommendation** explains the coverage
for that installation. A **Partial result** names what GSA could verify and a
remaining gap. For example, it can identify the installed Proton build while the
game's active renderer remains unknown.

Steam accepts `NAME=value %command%` or `NAME=value wrapper %command%`; `env` is
not required. When GOverlay stores the setting, use its generated launch line.
Supported overlaps show each assignment and established precedence. Per-game and
unselected global profiles remain separate; global values are not merged into
per-game values. Disabled Tweaks do not silently become active settings.

If a game's entire Steam launch option is `mangohud`, Steam passes it to the game
as an argument. When you meant to start MangoHud, **Advice** shows the exact edit
to `mangohud %command%`. GSA also recognizes misplaced GameMode and Gamescope
commands and the separate `--mangoapp` option for a Gamescope overlay.

Choose **Save assessment** to keep the displayed attempt. Open **Saved assessments**
in the library for all games, or in a game for its own captures. Select **Remove**
beside a capture and confirm, or select two captures for the same installation and
choose **Compare selected**. Saved results retain their capture times and findings.

Optional: **Import session log** reads one existing local Proton log and reassesses
saved configuration. The importer streams the full file with bounded memory and a
two-minute budget, validates the App ID, and rejects changing or mixed-session
files. Only recognized, redacted evidence is retained. **Imported log · Earlier
session** shows component labels, DLL-load names, Reflex/waitable observations and
limitations. Missing messages stay inconclusive. Assess/Retry does not reopen the
log; no fresh gameplay session is required. CLI equivalent:
`gsadvisor analyze GAME_KEY --session-log /absolute/path/to/log`.

Evidence dialogs support cross-paragraph selection, **Ctrl+A → Ctrl+C** while the
text area is focused, and **Copy all**. If a retry fails, copy **Assessment details**
or save that interrupted attempt before retrying again.

The quick launcher builds and opens the app without running the full test suite.
See [development setup](docs/development.md) for tooling and validation details.

## Install in your application menu

From the checkout, build and install a release binary for your user:

```sh
python3 scripts/install_desktop.py
```

Open **GameSetupAdvisor** from your application menu. The installer copies the
binary to `~/.local/bin` and adds a desktop entry under `$XDG_DATA_HOME/applications`
(normally `~/.local/share/applications`), plus the app icon and metadata. It needs no root privileges. Rerun it
after updating the source to replace the installed build.

To remove the installed app while keeping saved registrations and snapshots:

```sh
python3 scripts/install_desktop.py --uninstall
```

For a local Linux release archive containing the desktop app, CLI, checksums and
dependency notices, run `python3 scripts/package_release.py`. Output goes to
`target/dist/`. The archive includes installation instructions and the binaries'
runtime library requirements. GTK/libadwaita and system libraries are not bundled;
a build from a newer distribution may not run on an older one. No release is
published or installed by this command.

## Use the CLI

The CLI shares the assessment core and can be built without GTK or libadwaita:

```sh
cargo build --locked --bin gsadvisor
./target/debug/gsadvisor discover
./target/debug/gsadvisor analyze "GAME_KEY"
```

Replace `GAME_KEY` with the exact key printed by `discover`, not a path or Steam
App ID. Stop the selected game before assessment.

Add `--json` to `analyze` for structured output or `--preview-advice` to inspect
unapproved proposals for review. Previewing a proposal does not approve it.
Exit status `3` means partial coverage, `4` blocked, and `5` aborted.

```sh
./target/debug/gsadvisor --help
./target/debug/gsadvisor analyze --help
./target/debug/gsadvisor snapshot --help
```

## Data and settings

GameSetupAdvisor does not modify game or launcher settings. You make any changes
manually. Collection runs without elevated privileges and uses bounded reads;
inspected game files are never executed. The app can save its own registrations,
collection preferences and assessment snapshots locally.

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
