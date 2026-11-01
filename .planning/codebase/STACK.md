---
last_mapped_commit: 9cd31f3e025f935100b98921f4980e66073b076a
last_mapped_at: 2026-11-01
---
# Technology Stack

**Analysis Date:** 2026-11-01

## Languages

**Primary:**
- Rust, edition **2024**, toolchain and minimum Rust version **1.99.1**. The application is the `gamesetupadvisor` library plus two CLI binaries; package version is `0.1.0-dev` (`Cargo.toml`, `rust-toolchain.toml`, `src/lib.rs`, `src/main.rs`, `src/bin/gsadvisor.rs`).

**Secondary:**
- Python 3, with no repository-pinned interpreter version or third-party Python dependencies detected. Standard-library scripts orchestrate validation, synthetic CLI checks, fixture generation, and schema generation (`scripts/validate.py`, `scripts/check_collection.py`, `scripts/check_inspection.py`, `scripts/generate_pe_fixtures.py`, `scripts/generate_schemas.py`).
- POSIX shell for the validate-then-run development entry point; it uses `/bin/sh`, not Bash-specific syntax (`scripts/dev.sh`).
- TOML for package/tool policy and embedded knowledge; JSON/JSON Schema for serialized contracts and fixtures; YAML for GitHub Actions and synthetic launcher fixtures (`Cargo.toml`, `deny.toml`, `data/settings/catalog.toml`, `data/knowledge/advice.toml`, `schemas/automatic-v2.json`, `.github/workflows/ci.yml`, `tests/fixtures/lutris/0.5.22/game.yml`).

## Runtime

**Environment:**
- Native Linux command-line application. Both `gamesetupadvisor` and `gsadvisor` call the same CLI implementation; neither is a web server or separate service (`Cargo.toml`, `src/main.rs`, `src/bin/gsadvisor.rs`, `src/cli/mod.rs`).
- Rust standard-library synchronous I/O, a polling process-guard thread, and a bounded subprocess that re-executes the same binary for PE inspection. No asynchronous executor is declared (`src/guard/mod.rs`, `src/inspection/worker.rs`, `Cargo.toml`).
- Host collection reads Linux `/proc`, `/sys`, launcher files, selected game/prefix/runner files, and Vulkan ICD manifests. It does not execute launch commands or initialize a graphics API (`src/guard/procfs.rs`, `src/collection/system.rs`, `src/collection/io.rs`, `src/collection/chain.rs`).
- Runtime knowledge is embedded and evaluation is deterministic. No HTTP client, online lookup, telemetry service, or LLM provider is implemented. The network-aware advisor document is a design for approval, not an installed subsystem (`src/catalog.rs`, `src/advice/catalog.rs`, `src/collection/nvapi.rs`, `Cargo.toml`, `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md`).

**Package Manager:**
- Cargo supplied by the pinned Rust 1.99.1 toolchain; there is no independent Cargo version pin. Use locked dependency resolution (`rust-toolchain.toml`, `.cargo/config.toml`).
- Lockfile: present, format 4, at `Cargo.lock`. The separate development-only fuzz workspace has its own manifest and lockfile (`fuzz/Cargo.toml`, `fuzz/Cargo.lock`).
- The application package is not publishable to a registry: `publish = false` (`Cargo.toml`).

## Frameworks

**Core:**
- Clap **4.6.7** resolved from requirement `4.5`; builder-based command definitions, help, argument validation, and output flags. Default features are disabled; only `std`, `help`, `usage`, and `error-context` are enabled (`Cargo.toml`, `Cargo.lock`, `src/cli/mod.rs`, `src/cli/snapshots.rs`).
- Custom typed assessment engine, not a general-purpose rules framework. Settings rules, review gates, advice candidates, and recommendation conflict resolution live in application Rust modules (`src/rules.rs`, `src/rules/resolution.rs`, `src/advice/mod.rs`, `src/catalog.rs`).
- No frontend framework, HTTP framework, ORM, or application-server runtime is declared (`Cargo.toml`, `src/lib.rs`).

**Testing:**
- Rust's built-in test harness through `cargo test-all`, including unit tests and separate CLI/schema/history contracts (`.cargo/config.toml`, `src/collection/tests.rs`, `tests/cli_contract.rs`, `tests/report_contract.rs`, `tests/history_contract.rs`).
- `jsonschema` **0.60.2**, requirement `0.60`, with default features disabled, validates locally supplied checked-in schemas; `tempfile` **3.27.0**, requirement `3`, supplies isolated test directories (`Cargo.toml`, `Cargo.lock`, `tests/report_contract.rs`, `src/guard/procfs.rs`).
- Python standard-library executable checks cover unprivileged behavior, collection, settings, and worker/process-guard lifecycle. These are part of the shared gate, not a separate Python test framework (`scripts/validate.py`, `scripts/check_unprivileged.py`, `scripts/check_settings.py`, `scripts/check_inspection.py`, `scripts/check_collection.py`).
- Optional cargo-fuzz/libFuzzer harness with `libfuzzer-sys` pinned to **0.4.13**. Instrumented fuzzing requires an additional nightly Rust toolchain; it is separate from the application workspace and regular stable-toolchain tests (`fuzz/Cargo.toml`, `fuzz/fuzz_targets/pe.rs`, `fuzz/README.md`).

**Build/Dev:**
- rustup pins `rustfmt`, Clippy, rust-analyzer, and `rust-src` with Rust **1.99.1** (`rust-toolchain.toml`).
- Cargo aliases centralize formatting, all-target checking, warnings-as-errors Clippy, tests, and documentation. The shared validator also makes rustdoc warnings fatal (`.cargo/config.toml`, `scripts/validate.py`).
- `cargo-deny` **0.20.2** is the documented/install-in-CI version. Dependency checks cover the main and fuzz workspaces (`.github/workflows/ci.yml`, `scripts/validate.py`, `deny.toml`, `fuzz/deny.exceptions.toml`).
- GitHub Actions runs the code and dependency gates on **ubuntu-24.04**, using commit-pinned checkout and Rust toolchain actions (`.github/workflows/ci.yml`).
- `.editorconfig` specifies UTF-8, LF, a final newline, four-space general indentation, and two-space indentation for Markdown/YAML/JSON/TOML (`.editorconfig`).

## Key Dependencies

Versions below are resolved in `Cargo.lock`; preserve the intentionally narrow features declared in `Cargo.toml`.

**Critical:**

| Dependency | Requirement → resolved | Purpose and implementation |
| --- | --- | --- |
| `serde` | `1` → **1.0.229** | Derive-based typed JSON/TOML models, strict unknown-field handling, and controlled serialization (`Cargo.toml`, `src/model.rs`, `src/privacy.rs`). |
| `serde_json` | `1` → **1.0.154** | Reports, registrations, history, launcher JSON, and bounded worker packets (`Cargo.toml`, `src/reports.rs`, `src/storage.rs`, `src/snapshots/store.rs`, `src/inspection/worker.rs`). |
| `schemars` | `1` → **1.2.3** | Generate JSON Schemas from Rust types; emitted contracts use JSON Schema draft 2020-12 (`Cargo.toml`, `src/model.rs`, `src/reports.rs`, `schemas/automatic-v2.json`). |
| `toml` | `1.1` → **1.1.8+spec-1.1.0** | Parse embedded settings, advice, and release-reference catalogs; only `parse` and `serde` features are enabled (`Cargo.toml`, `src/catalog.rs`, `src/advice/catalog.rs`, `src/collection/nvapi.rs`). |
| `object` | `0.40` → **0.40.0** | Static PE parsing with `read_core`, `pe`, and `std` only; bounded demand-read parsing rather than loading or executing game binaries (`Cargo.toml`, `src/inspection/pe.rs`, `src/inspection/reader.rs`). |
| `sha2` | `0.10` → **0.10.9** | SHA-256 for file identity, catalog fingerprints, discovered-game keys, and snapshot integrity (`Cargo.toml`, `src/inspection/worker.rs`, `src/catalog.rs`, `src/collection/discovery.rs`, `src/snapshots/mod.rs`). |

**Infrastructure:**
- `rustix` **1.1.6**, requirement `1`, with `fs`, `process`, and `thread`: descriptor-relative filesystem access, no-follow opens, private storage, process management, resource limits, and worker hardening (`Cargo.toml`, `Cargo.lock`, `src/collection/io.rs`, `src/storage.rs`, `src/snapshots/store.rs`, `src/inspection/worker.rs`).
- `rusqlite` exactly **0.40.2**, using `bundled`, `serialize`, `limits`, and `hooks`; its locked native binding is `libsqlite3-sys` **0.38.2**. SQLite only projects a read-only in-memory copy of Lutris's library database; it is not the application's persistence engine (`Cargo.toml`, `Cargo.lock`, `src/collection/lutris_library.rs`).
- Text VDF/KeyValues, binary Steam appinfo v28/v29, restricted mapping-only YAML, and scalar INI are custom bounded parsers, not additional parser SDKs. Extend these explicit format contracts rather than assuming full launcher-format support (`src/collection/formats.rs`, `src/collection/appinfo.rs`, `src/collection/tools.rs`).

## Configuration

**Environment:**
- Use absolute `HOME`/XDG paths. Launcher discovery requires `HOME`; configuration and data roots default to `~/.config` and `~/.local/share`. `XDG_SESSION_TYPE` is optional and only `x11`/`wayland` values are recorded (`src/collection/discovery.rs`, `src/collection/mod.rs`, `src/collection/system.rs`).
- Store manual profiles and integration policies under `XDG_CONFIG_HOME/gamesetupadvisor`; snapshots under `XDG_DATA_HOME/gamesetupadvisor/snapshots`; experience marks under `XDG_STATE_HOME/gamesetupadvisor/snapshot-marks` (`src/storage.rs`, `src/collection/policy.rs`, `src/snapshots/store.rs`).
- No dotenv loader, application API keys, or database connection URL is required. Configuration comes from CLI arguments, explicitly read OS environment variables, private application JSON, and embedded catalogs (`Cargo.toml`, `src/cli/mod.rs`, `src/collection/discovery.rs`, `src/storage.rs`).
- Treat launcher environment declarations as input facts, not environment variables to set for this tool. Launch syntax is parsed without shell evaluation, and inspection workers receive a cleared environment (`src/launch.rs`, `src/collection/adapters.rs`, `src/collection/chain.rs`, `src/inspection/worker.rs`).
- Knowledge versions are independently tracked: settings catalog **0.2.1**, advice catalog **0.1.0**, and DXVK-NVAPI references **0.1.0**, with reference release **0.9.3**. They are compiled with `include_str!`, not loaded from a remote service (`data/settings/catalog.toml`, `data/knowledge/advice.toml`, `data/components/dxvk-nvapi.toml`, `src/catalog.rs`, `src/advice/catalog.rs`, `src/collection/nvapi.rs`).
- Preserve the current review boundary: settings and advice candidates are draft; `analyze --preview-advice` exposes unapproved candidates without activating them (`data/settings/catalog.toml`, `data/knowledge/advice.toml`, `src/cli/mod.rs`, `src/advice/catalog.rs`).

**Build:**
- Package, binary entry points, dependency features, and lint policies: `Cargo.toml`. Application Rust forbids unsafe code; Clippy `all` is enabled. The development profile optimizes `sha2` at level 3 so hashes remain usable under worker CPU limits (`Cargo.toml`).
- Toolchain and standard commands: `rust-toolchain.toml`, `.cargo/config.toml`, `scripts/validate.py`, `scripts/dev.sh`.
- Dependency policy permits a specified permissive-license allowlist, denies yanked packages, wildcard dependencies, and unknown registries/git sources; the fuzz exception scopes NCSA to `libfuzzer-sys` (`deny.toml`, `fuzz/deny.exceptions.toml`).
- Regenerate contracts intentionally: `scripts/generate_schemas.py` calls the built CLI for seven current schema variants; `examples/update_contracts.rs` updates the manual-report schema and goldens. Tests compare schemas/goldens rather than rewriting them (`scripts/generate_schemas.py`, `examples/update_contracts.rs`, `tests/report_contract.rs`).
- Keep the assessment core independent of CLI/host collection; use English throughout and synthetic data in tests. These are explicit repository instructions (`CONTRIBUTING.md`).

Standard commands defined/documented by `README.md`, `.cargo/config.toml`, and `scripts/validate.py`:

```sh
cargo build --locked
cargo run --locked --bin gsadvisor -- --help
cargo fmt-check
cargo lint
cargo test-all
python3 scripts/validate.py --group code
python3 scripts/validate.py --group dependencies
./scripts/dev.sh --version
```

## Platform Requirements

**Development:**
- Linux, rustup/Cargo with the pinned components, Python 3, and a native C build toolchain for bundled SQLite. No Node.js toolchain, Python virtual environment, or external database server is part of the declared application build (`rust-toolchain.toml`, `Cargo.toml`, `scripts/validate.py`).
- Install `cargo-deny` 0.20.2 for the full gate; the code-only group does not require it. Dependency downloads and advisory refreshes are development-network activity, not application runtime integrations (`scripts/validate.py`, `.github/workflows/ci.yml`, `docs/development.md`).
- Run checks as a normal user without effective capabilities. Smoke checks expect host debug binaries in the default Cargo output directory, not a cross-compilation target or custom target-directory override (`scripts/check_unprivileged.py`, `scripts/check_collection.py`, `scripts/check_inspection.py`, `docs/development.md`).
- Optional instrumented PE fuzzing additionally needs cargo-fuzz and nightly Rust (`fuzz/README.md`, `fuzz/Cargo.toml`).

**Production:**
- Deployment target is a local, unprivileged Linux CLI, not cloud hosting or a daemon. No release-packaging/publishing deployment job is configured (`Cargo.toml`, `.github/workflows/ci.yml`, `README.md`).
- Guarded collection requires adequate host `/proc` visibility and a stopped selected game. Root/effective-root execution, recognized containers/Flatpak sandbox markers, and nested PID namespaces are blocked by the guard. Reading Flatpak launcher installations from the ordinary host is supported; running the advisor inside a Flatpak sandbox is a different case (`src/guard/procfs.rs`, `src/collection/discovery.rs`).
- PE workers depend on Linux parent-death signals, `no_new_privs`, and resource limits; they use a 5-second wall limit, 2-second CPU limit, and 512 MiB address-space limit. Native ELF executables are not inspected by this PE-only worker (`src/inspection/worker.rs`, `src/inspection/pe.rs`, `docs/native-linux.md`).
- Application-owned storage requires writable private XDG locations. Launcher/game/prefix/runner data remains read-only, and no system-wide service or privileged helper is required (`src/storage.rs`, `src/collection/policy.rs`, `src/snapshots/store.rs`, `src/collection/io.rs`).

---

*Stack analysis: 2026-11-01*
