# GameSetupAdvisor

Read-only, per-game setup advice for Linux®: compare a game's launcher, runner,
components and settings with sourced rules, then recommend manual changes.

**Development status:** Phase 1 manual-input core. Register games and named launch
profiles, evaluate supplied settings, and export text or versioned JSON reports.
The initial catalog remains **draft** pending human source/applicability review,
so reports explain the available evidence but do not recommend changes yet.
Game-file inspection, process guarding and launcher adapters are later phases
in [PLAN.md](PLAN.md).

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

## Try a local assessment

The path is recorded as supplied; Phase 1 does not open or inspect it:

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

## Development checks

Install the pinned dependency checker once, then run the shared validation gate:

```sh
cargo install cargo-deny --version 0.20.2 --locked
python3 scripts/validate.py
```

The gate checks formatting, compilation, Clippy (warnings are errors), tests,
documentation, unprivileged CLI behavior and dependency licenses/advisories.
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

## License and affiliation

[MIT](LICENSE), copyright holder as recorded in the upstream license.

GameSetupAdvisor is an independent project. It is not affiliated with, endorsed by
or sponsored by Valve (Steam, Proton), the Wine project, Lutris, Heroic Games
Launcher, Faugus Launcher, GOverlay, Linus Torvalds or the Linux Foundation. Product
names are used only to describe what the tool reads and supports and belong to
their owners.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
