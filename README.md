# GameSetupAdvisor

Read-only, per-game setup advice for Linux®: compare a game's launcher, runner,
components and settings with sourced rules, then recommend manual changes.

**Development status:** Automatic discovery/guarded collection, Phase 4 history and rule resolution,
and Steam native-Linux/runtime-aware reporting.
Select a discovered game to collect supported launcher settings, system details
and static game/prefix/runner evidence in one assessment.
Space Marine 2 saved settings and exact runner/component artifacts are collected.
The earlier [frame-generation recommendation is suspended](docs/space-marine-2.md):
those facts did not establish game-side low-latency integration or a tested conflict.
All four rules in the original settings catalog are draft and withhold recommendations.
An [advice-first review preview](docs/advice.md) now connects CS2 saved settings
and Space Marine 2 cases to proposed manual actions, conditions and rollback steps.
Use `analyze GAME --preview-advice` to review the four new draft candidates.
The first [real-setup review](docs/advice-review.md) contains the three proposals
that matched the local installations.
The agreed next direction is a deterministic, LLM-free advisor with general
whole-setup checks, impact-based prioritization and disclosed network lookups.
Evaluation covers relevant settings even when their findings are omitted from
the default summary. The
[design is pending approval](docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md);
the current binary still uses embedded knowledge.
CS2 assessments now recognize the legacy Goverlay/CachyOS launch chain and collect
[saved video configuration](docs/cs2.md) automatically.
See the [implemented scope and limits](docs/phase3.md) and [PLAN.md](PLAN.md).

**Normal workflow:** `discover` → `analyze GAME`. Steam and Faugus have supported
format subsets; Lutris and Heroic have explicitly limited reading. Manual inputs
remain optional fallback/development interfaces. Unknown facts are coverage gaps,
not mandatory form fields.

## Build and run

The project pins Rust 1.99.1 through `rust-toolchain.toml`. With rustup installed:

```sh
./scripts/dev.sh
./scripts/dev.sh --version
```

The development runner performs the full validation gate, then starts the CLI.
With no arguments it displays help; supplied arguments are passed to the program.
It works from any directory when invoked by its path. Install cargo-deny once
as shown under [development checks](#development-checks).

To build or run individual commands directly:

```sh
cargo build --locked
cargo run --locked -- --help
cargo run --locked -- --version
cargo run --locked --bin gsadvisor -- --help
```

`gamesetupadvisor` and `gsadvisor` are two binary entry points for the same CLI.
Neither command requires root. Dependency downloads happen during development;
the application is offline by default.

## Automatic assessment

Run these commands from the project directory after building. `GAME` means the
exact key printed by `discover`, not a directory or a bare Steam App ID. Replace
`GAME` below with that key. `--json` selects structured output.

```sh
./target/debug/gsadvisor discover
./target/debug/gsadvisor analyze GAME
./target/debug/gsadvisor analyze GAME --json
```

Discovery reads identity/index metadata and can run while a game runs. Stop the
selected game before analysis; one process guard covers settings and binary reads.
The tool selects relevant binaries automatically. Included components, configured
declarations and actual use remain separate. A partial report (exit **3**) is
expected with unknown facts or draft rules; blocked/aborted exits are **4/5**.

Automatic assessments also identify exact DXVK-NVAPI 0.9.2/0.9.3 release artifacts
offline and show 0.9.3 OMM/Reflex prerequisites with source-labelled NVAPI settings.
Custom builds and effective runtime use can remain unknown. Automatic JSON uses
[schema v2](schemas/automatic-v2.json); see the [release-reference contract](docs/catalog.md#offline-dxvk-nvapi-release-reference).

An **integration instance** is one launcher installation type, such as native Steam
or Flatpak Steam. Its policy is `auto` (discover if present), `enabled` (also report
if missing), or `disabled` (skip that instance). Policies live privately in
`$XDG_CONFIG_HOME/gamesetupadvisor/integrations.json`, normally under `~/.config`.

```sh
./target/debug/gsadvisor integrations
./target/debug/gsadvisor integrations steam-flatpak disabled
./target/debug/gsadvisor schema --automatic
```

See [Phase 3](docs/phase3.md) for format coverage, limits, provenance and validation.

### Native Linux games and Steam Linux Runtime

Reports distinguish the **launcher-selected platform** from the compatibility
tool and any declared Steam Linux Runtime dependency. A native game can select
Steam Linux Runtime directly; Proton can depend on the same runtime while running
a Windows game. Installed runtime directories alone do not establish either case.

For a declared native-Linux selection, reports focus on collected configuration,
runtime and system evidence. The Windows-only settings catalog and DXVK-NVAPI
release advice are outside that assessment scope. Native ELF executables and
launch scripts are explicitly **not inspected** by the current binary worker.
An opaque wrapper remains an explicit gap, even when Steam's platform declaration
is known. See [native-Linux coverage](docs/native-linux.md).

Steam argument-only launch options (for example `-novid +fps_max 0`) are accepted
as literal game arguments. Environment assignments and recognized wrappers are
interpreted only in a `%command%` template; shell evaluation is never performed.

## Save and compare assessments

Settings include a [recommendation-resolution result](docs/rule-resolution.md):
source strength and evidence rank are explicit, and conflicting or unresolved
reviewed rules withhold advice. A stronger source never silently overrides a
contradictory recommendation. The saved-frame-generation exclusion's earlier
approval is historical; its replacement and the three initial rules are draft.

From the project directory, use `GAME` from `discover`. Replace `BEFORE` and
`AFTER` with full snapshot IDs from `snapshot list`. `save` collects under the
normal process guard; the other commands use saved history only.

```sh
./target/debug/gsadvisor snapshot save GAME
./target/debug/gsadvisor snapshot list GAME
./target/debug/gsadvisor snapshot compare BEFORE AFTER
./target/debug/gsadvisor snapshot mark AFTER worked-well
./target/debug/gsadvisor snapshot reassess AFTER --json
```

Snapshots retain the redacted report and original coverage/rule versions under
the tool's XDG data directory. Experience marks are stored separately in its XDG
state directory. See [history, identity and storage limits](docs/history.md).

## Manual games, profiles and input sources

- **Game ID**: the label you chose when registering, such as `space-marine-2`.
  `list` shows saved labels. This is not a Steam App ID or a directory path.
- **Profile**: an independent set of manual inputs saved by GameSetupAdvisor.
  `--profile low-latency` selects the record with that name; the name itself does
  not enable low latency or select a launcher preset. Omitting `--profile` selects
  `default`. New profiles do not inherit another profile's values.
- **Game directory (`register --path`)**: the full directory saved in that profile.
- **File selection (`inspect --file`)**: a path inside that saved directory. It is
  relative to the game directory, not to your terminal's current directory.

| Command | Inputs used | What it does |
| --- | --- | --- |
| `discover` | Enabled launcher indexes and local registrations | Lists game keys without collecting settings or binary contents |
| `analyze` | One discovered game key | Guarded automatic collection and one sourced assessment |
| `integrations` | Optional instance and policy | Lists policies or atomically saves one policy in this tool's private area |
| `register` | The directory and optional settings/declarations you supply | Saves a new local game/profile record; does not apply settings to the game |
| `list` | This tool's saved game/profile names | Lists records you can select |
| `check` | The selected record's saved manual settings and built-in rules | Assesses those inputs; does not collect current launcher/game/system settings |
| `inspect` | The selected record's saved directory, your `--file` selections and process metadata for the guard | Reads selected files as data; does not assess the profile's launch settings |

Saving manual inputs does not synchronize
them with Steam, and selecting a profile does not apply it. `inspect` results are
not merged into saved profiles or later `check` reports.

See the [usage and input-source guide](docs/usage.md) for exactly what is saved,
what remains unknown, and a worked Space Marine 2 example.

## Try a manual assessment

Registration records the path as supplied; `check` only evaluates stored facts:

In this example, `demo` is a new label and `/path/to/game` must be replaced with
your full game directory. Registration and both `check` commands use `default`;
`list` shows all saved game/profile names.

```sh
./scripts/dev.sh register demo --path /path/to/game \
  --launch-options 'PROTON_USE_WINED3D=0 %command%'
./scripts/dev.sh list
./scripts/dev.sh check demo
./scripts/dev.sh check demo --json
```

After building, use `./target/debug/gsadvisor` for the same commands without
rerunning development validation. `register --help` lists the optional component,
API and frame-generation declarations. Use `--profile another-name` on `register`
and `check` for another launch profile; an existing registration is never overwritten.

**Exit code 3 means a partial report**, as expected while rules are draft or
evidence is unknown. JSON reports still go to stdout. Local registrations retain
the supplied path privately under `$XDG_CONFIG_HOME/gamesetupadvisor/registrations/`
(default `~/.config/gamesetupadvisor/registrations/`); reports replace it with `$GAME`.
Raw launch commands and unrecognized environment fields are discarded.

See [Phase 1 contracts and usage](docs/phase1.md) and the
[report schema](schemas/report-v1.json).

## Inspect selected DLL/EXE files

With the game stopped, select paths relative to the directory saved by `register
--path`. For example, if that directory is `/games/example` and the full filename
is `/games/example/bin/game.exe`, supply **`--file bin/game.exe`**. Keep quotes
around paths containing spaces. The examples below assume the saved `demo`
profile has these files inside its game directory:

```sh
./target/debug/gsadvisor inspect demo --file bin/game.exe --file bin/d3d12.dll
./target/debug/gsadvisor inspect demo --file bin/game.exe --json
./target/debug/gsadvisor schema --inspection
```

To select a different saved directory/profile, add `--profile PROFILE_NAME` to
`inspect`. The command uses that record's directory; its saved environment values,
launch options and feature declarations are not used to interpret the files. Repeat
`--file` to inspect multiple files; imported DLLs are not followed automatically.

The guard blocks collection when the target is detected or process visibility is
insufficient, and aborts workers on detected startup. Files are read as data in a
bounded worker. Files up to 1 GiB use streaming hashes and a bounded 64 MiB
PE-data cache rather than whole-file buffers. Symlinks and recursive discovery
are unsupported. Complex layouts can reach parser limits; slow reads can reach
worker time limits. See [large-file inspection](docs/large-pe.md).
Results show included references and numeric versions; configured/runtime use and
component fork identity remain unknown. Successful collection currently produces
a **partial report (exit 3)** because coverage is limited. Blocked/aborted exits
are **4/5**. See [Phase 2 usage and verification](docs/phase2.md), the
[guard contract](docs/process-guard.md) and [inspection schema](schemas/inspection-v1.json).

## Development checks

Install the pinned dependency checker once, then run the shared validation gate:

```sh
cargo install cargo-deny --version 0.20.2 --locked
python3 scripts/validate.py
```

The gate checks formatting, compilation, Clippy (warnings are errors), tests,
documentation, 18 CLI settings scenarios, automatic discovery/analysis contracts,
synthetic guard/worker lifecycle checks,
unprivileged CLI behavior and dependency licenses/advisories.
CI runs the same script. For code-only checks use `--group code`; for individual
steps use `cargo fmt-check`, `cargo check-all`, `cargo lint`, or `cargo test-all`.

Run checks as a normal user with no effective capabilities. Keep the included
lockfile under version control. Repository text, code, diagnostics and reports
are English-only. See [development tooling](docs/development.md) for details.

## Neovim and language-server support

`rust-toolchain.toml` includes **rust-analyzer**, **rust-src**, **rustfmt** and
**Clippy** for Rust 1.99.1. Configure your LSP client to run `rust-analyzer` from
the project directory. This provides completion, navigation, type information
and compiler diagnostics; `rust-src` supplies standard-library navigation.

Neovim uses its native LSP API with `nvim-lspconfig` for Cargo workspace discovery.
The [Neovim configuration](docs/development.md#neovim) enables rust-analyzer,
Clippy diagnostics on save and integration with existing completion/formatting.

## Product contract

- Show available settings, prerequisites, configured values and evidence-backed advice.
- Preserve the distinction between included, configured and historically observed features.
- Treat unknown evidence as unknown, with explicit coverage gaps.
- Inspect game files statically before launch; stop on detected game start.
- Keep game, prefix and launcher files read-only.
- Operate unprivileged, with no telemetry and no runtime hooking or injection.
- Keep reports and snapshots redacted and application-owned data under XDG directories.

Process detection has limitations and cannot guarantee zero overlap with startup.
There is no anti-cheat guarantee or promised performance increase.

## Project documents

- [Implementation plan](PLAN.md)
- [Decision log](docs/decisions.md)
- [Coverage and development-machine inventory](docs/coverage.md)
- [Source register](docs/sources.md)
- [Phase 0 probes](docs/probes.md)
- [Initial catalog and version model](docs/catalog.md)
- [Contribution conventions](CONTRIBUTING.md)
- [Development tooling](docs/development.md)
- [Phase 1 contracts and usage](docs/phase1.md)
- [Phase 2 contracts and verification](docs/phase2.md)
- [Phase 3 automatic collection and coverage](docs/phase3.md)
- [Usage: games, profiles and information sources](docs/usage.md)

## License and affiliation

[MIT](LICENSE), copyright holder as recorded in the upstream license.

GameSetupAdvisor is an independent project. It is not affiliated with, endorsed by
or sponsored by Valve (Steam, Proton), the Wine project, Lutris, Heroic Games
Launcher, Faugus Launcher, GOverlay, Linus Torvalds or the Linux Foundation. Product
names are used only to describe what the tool reads and supports and belong to
their owners.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
