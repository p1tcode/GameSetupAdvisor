---
last_mapped_commit: 9cd31f3e025f935100b98921f4980e66073b076a
last_mapped_at: 2026-11-01
---
# Coding Conventions

**Analysis Date:** 2026-11-01

## Naming Patterns

**Files:**
- Use lowercase `snake_case.rs` for Rust modules: `src/launch.rs`, `src/collection/steam_execution.rs`, and `src/collection/space_marine_2.rs`.
- Use `mod.rs` as the facade for a multi-file subsystem, with focused implementation files such as `model.rs`, `presentation.rs`, and `catalog.rs`; see `src/advice/mod.rs` and `src/collection/mod.rs`.
- Put public-behavior integration tests in `tests/*_contract.rs`; put internal tests in `src/<subsystem>/tests.rs` or named companion files such as `src/collection/native_tests.rs`.
- Use `snake_case.py` for standalone development checks and generators, as in `scripts/check_inspection.py` and `scripts/generate_pe_fixtures.py`.
- Keep serialized-contract filenames explicitly versioned and hyphenated: `schemas/report-v1.json`, `schemas/automatic-v2.json`, and `schemas/snapshot-v1.json`.

**Functions:**
- Use `snake_case`, with short operation names inside a clear module: `launch::parse` in `src/launch.rs`, `rules::assess` in `src/rules.rs`, and `snapshots::reassess` in `src/snapshots/mod.rs`.
- Name constructors and boundary helpers by their contract: `Catalog::builtin`, `Catalog::validate`, `Registry::from_environment`, and `PrivatePath::new` in `src/catalog.rs`, `src/storage.rs`, and `src/privacy.rs`.
- Give tests descriptive behavior/invariant names, such as `disabled_instances_are_never_touched` in `src/collection/tests.rs` and `input_order_does_not_change_assessment_or_json_bytes` in `tests/report_contract.rs`.

**Variables:**
- Use `snake_case` for bindings and fields; use `SCREAMING_SNAKE_CASE` for constants such as `MAX_INPUT`, `POLL_MS`, and `TOOL_ID` in `src/launch.rs`, `src/guard/mod.rs`, and `src/lib.rs`.
- Short locals such as `r`, `c`, and `key` occur inside evaluators; keep public field names semantic, as in `configured_tools`, `setting_sources`, and `knowledge_sha256` in `src/collection/model.rs` and `src/advice/mod.rs`.
- Python scripts use uppercase module constants (`ROOT`, `BINARY`) and snake_case helpers; follow `scripts/check_settings.py` and `scripts/check_inspection.py`.

**Types:**
- Use PascalCase for structs, enums, traits, and enum variants: `LaunchProfile`, `SettingValue`, `CollectionIssue`, and `Host` in `src/model.rs`, `src/collection/model.rs`, and `src/collection/io.rs`.
- Serialize ordinary enum vocabularies as `snake_case`; `src/model.rs` centralizes repeated derives and serde naming in the `vocabulary!` macro.
- Preserve external setting names with explicit serde renames rather than changing Rust naming: `EnvironmentKey::UseWined3d` serializes as `PROTON_USE_WINED3D` in `src/model.rs`.
- Use validated newtypes for constrained/private values: `GameId` in `src/model.rs`, `Revision` and `VersionLabel` in `src/versions.rs`, `PrivatePath` in `src/privacy.rs`, and snapshot `Id` in `src/snapshots/model.rs`.

## Code Style

**Formatting:**
- Use the Rust 2024 edition and pinned Rust 1.99.1 toolchain from `Cargo.toml` and `rust-toolchain.toml`.
- Apply Rust formatting with `cargo fmt --all`; check it with `cargo fmt-check`, defined as `cargo fmt --all --check` in `.cargo/config.toml`.
- No custom rustfmt configuration is present. Follow the pinned formatter rather than introducing manual alignment; representative formatted code is in `src/model.rs` and `src/privacy.rs`.
- `.editorconfig` requires UTF-8, LF endings, a final newline, and spaces: four-space indentation by default, two spaces for Markdown, YAML, JSON, and TOML.
- Python uses four-space blocks but mixed single/double string quotes; preserve the local style in `scripts/check_inspection.py` and `scripts/validate.py`. A Python formatting/linting gate is not configured in `scripts/validate.py`.
- Preserve pretty JSON plus a terminal newline for CLI/report output; see `src/reports.rs::json` and `src/cli/mod.rs::execute`.

**Linting:**
- `Cargo.toml` forbids unsafe Rust in the application package and enables Clippy's `all` group at warning level.
- Run `cargo lint` for strict Clippy: `.cargo/config.toml` expands it to `clippy --locked --workspace --all-targets --all-features -- -D warnings`.
- `scripts/validate.py` additionally checks compilation, formatting, tests, documentation, binaries, smoke scenarios, fixtures, and dependency policy. `.github/workflows/ci.yml` invokes its `code` and `dependencies` groups in separate jobs.
- Documentation warnings become errors through `RUSTDOCFLAGS=-D warnings` inside `scripts/validate.py`; `cargo doc-check` alone does not set that flag.
- Keep dependencies within `deny.toml`: license policy includes development dependencies; wildcard requirements and unknown registries/Git sources are denied. The validator checks both `Cargo.toml` and `fuzz/Cargo.toml` dependency graphs.
- These are configured checks, not checks executed during this mapping; the evidence is `.cargo/config.toml`, `Cargo.toml`, and `scripts/validate.py`.

**Project constraints:**
- Use English for code, comments, output, documentation, and catalog text, as required by `CONTRIBUTING.md`.
- Keep the assessment core independent of CLI and host collection. Preserve the offline, unprivileged, read-only runtime constraints in `CONTRIBUTING.md`, `src/rules.rs`, and `src/collection/io.rs`; application-owned registration/history writes live in `src/storage.rs` and `src/snapshots/store.rs`.
- Use synthetic test inputs, record pinned source/review metadata, and distinguish draft claims from reviewed advice; see `CONTRIBUTING.md`, `src/catalog.rs`, `src/rules/tests.rs`, and `src/advice/tests.rs`.
- Project-local skill directories `.claude/skills/` and `.agents/skills/` are not present. Repository guidance comes from `CONTRIBUTING.md` and `docs/development.md`.
- Treat `PLAN.md` and `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md` as requirements/design context, not proof that proposed dependencies, source-resolution behavior, or acceptance checks are implemented. Use `Cargo.toml`, `src/lib.rs`, and `scripts/validate.py` to establish the executable state.

## Import Organization

**Order:**
1. In modules such as `src/catalog.rs`, standard-library imports come first.
2. External crates follow, grouped with brace imports where useful.
3. Local `crate::` imports follow the external group.

This is an observed layout, not an enforced repository-wide grouping rule: `src/storage.rs` and `src/collection/io.rs` put local imports first and `std` last. Preserve the surrounding file's grouping and let rustfmt arrange members.

Actual layout from `src/catalog.rs`:

```rust
use std::collections::BTreeSet;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::model::*;
```

**Path Aliases:**
- Use Rust module paths: `crate::` for crate-local code, `super::` in internal tests, and `gamesetupadvisor::` from binaries/integration tests; see `src/rules.rs`, `src/guard/tests.rs`, and `tests/core_contract.rs`.
- Local import aliases shorten domain vocabulary, for example `use super::model::CollectionIssue as Issue` in `src/collection/io.rs`; there is no application-specific path-alias configuration in `Cargo.toml`.
- Wildcard domain-model imports are an established pattern (`crate::model::*`, `use super::*`), as shown in `src/launch.rs` and `src/rules/tests.rs`; do not assume a wildcard-import ban.

## Error Handling

**Patterns:**
- Return `Result<T, &'static str>` for many validation, storage, and public orchestration errors. Propagate with `?` and replace lower-level error text with fixed messages, as in `src/catalog.rs`, `src/storage.rs`, and `src/snapshots/mod.rs`.
- Avoid leaking raw filesystem paths, malformed input, or parser diagnostics through errors. `Registry::load` in `src/storage.rs` maps deserialization failure to a fixed schema/registration message; `src/cli/mod.rs::run` replaces ordinary clap errors with a generic usage message.
- Use typed failure vocabularies for collection and inspection (`CollectionIssue`, `FileIssue`, `GuardReason`) rather than free-form report strings; see `src/collection/model.rs`, `src/inspection/model.rs`, and `src/guard/mod.rs`.
- Preserve incomplete evidence as diagnostics, coverage gaps, partial reports, or blocked/aborted states rather than silently substituting success. Examples are `launch::parse` in `src/launch.rs` and manual-registration collection in `src/collection/mod.rs`.
- Keep absence distinct from explicit false and unsupported values: `Fact<T>::value` is `Option<T>`, while `SettingValue::Unknown` is explicit unrecognized configuration in `src/model.rs` and `src/launch.rs`.
- At the CLI boundary, errors carry `(i32, &'static str)`; `usage` returns exit 2, and `emit` maps output failure to exit 1. Report statuses map to 0 completed, 3 partial, 4 blocked, 5 aborted, and 1 failed in `src/cli/mod.rs`.
- Production `expect` calls exist for internal assumptions, such as required clap arguments and guard locks; tests freely use `unwrap`. Keep externally supplied input on a fallible path rather than extending invariant-only panics; see `src/cli/mod.rs`, `src/guard/mod.rs`, and `tests/cli_contract.rs`.

Actual validated-constructor pattern from `src/catalog.rs`:

```rust
impl Catalog {
    pub fn builtin() -> Result<Self, &'static str> {
        let catalog: Self = toml::from_str(BUILTIN).map_err(|_| "invalid built-in catalog")?;
        catalog.validate()?;
        Ok(catalog)
    }
}
```

## Logging

**Framework:** No application logging framework is declared in `Cargo.toml`. `src/cli/mod.rs` uses `eprintln!` for errors and a locked stdout writer for output.

**Patterns:**
- Keep stdout exclusively usable as the selected text/JSON result and send errors to stderr; `tests/cli_contract.rs` and `scripts/check_settings.py` assert this separation, including partial reports.
- Return diagnostics inside structured reports instead of printing from evaluators/parsers; follow `src/launch.rs`, `src/rules.rs`, and `src/collection/model.rs`.
- Preserve privacy in formatting as well as serialization: `PrivatePath` prints/serializes as `$GAME` in `src/privacy.rs`; private process metadata deliberately lacks `Debug`/`Serialize` in `src/guard/mod.rs`.
- Development scripts may print commands and PASS/SKIP summaries; these are test/tool output, not runtime telemetry. See `scripts/validate.py` and `scripts/check_inspection.py`.

## Comments

**When to Comment:**
- Explain capability boundaries and intentionally unsupported behavior: module headers in `src/launch.rs`, `src/collection/io.rs`, and `src/rules.rs` state their restricted responsibilities.
- Document security or determinism rationale near the implementation: private raw-path storage in `src/storage.rs`, omitted private metadata derives in `src/guard/mod.rs`, and canonical JSON ordering in `src/snapshots/mod.rs`.
- Label fabricated approvals and evidence precisely. `src/rules/tests.rs` and `src/advice/tests.rs` explicitly say synthetic review records do not approve production source claims.
- Keep source provenance and review decisions in the documentation/catalog workflow required by `CONTRIBUTING.md`, including `docs/decisions.md` and `docs/sources.md`.

**Rustdoc (instead of JSDoc/TSDoc):**
- Use `//!` for module-level responsibility and `///` for focused public API/field semantics; examples are `src/lib.rs`, `src/model.rs`, and `src/snapshots/mod.rs::reassess`.
- Rustdoc is not applied uniformly to every public item; `Cargo.toml` does not configure `missing_docs`. No executable Rustdoc examples are detected in `src/`.
- Python scripts use module and helper docstrings, as in `scripts/validate.py` and `scripts/check_inspection.py`.

## Function Design

**Size:**
- No explicit function-length limit is configured in `Cargo.toml`. Use small validation/parsing helpers around bounded operations, following `src/launch.rs` and `src/advice/declarations.rs`; larger orchestration/dispatch functions exist in `src/collection/mod.rs` and `src/cli/mod.rs`.

**Parameters:**
- Borrow inputs with `&str`, `&Path`, slices, and references to domain structs. Examples include `launch::parse(options: &str, environment: &[String])` in `src/launch.rs` and `rules::assess(registration: &Registration)` in `src/rules.rs`.
- Pass dependencies explicitly at I/O boundaries: collection receives a `Host`, process monitoring uses `Scanner`, and test storage accepts isolated paths. See `src/collection/io.rs`, `src/guard/mod.rs`, and `src/snapshots/store.rs`.
- Use explicit mutation (`&mut`) for an accumulator/evaluation step and owned structs for results; see `src/launch.rs::assignment_value` and `src/rules/resolution.rs::resolve`.
- Keep observations typed with both provenance and evidence kind instead of passing arbitrary strings; `Fact<T>` in `src/model.rs` owns `value`, `origin`, and `kind`.

**Return Values:**
- Return typed report/model values from evaluation, optional values where interpretation is unavailable, and `Result` for rejected operations; see `src/rules.rs`, `src/versions.rs`, and `src/storage.rs`.
- Keep rendering separate from evaluation: `src/reports.rs` exposes `text -> String`, `json -> Result<String, serde_json::Error>`, and schema generation; `src/advice/presentation.rs` renders advice models.
- Preserve deterministic ordering with `BTreeMap`/`BTreeSet`, explicit sorting, and canonical snapshot encoding. This is observable behavior, tested in `tests/report_contract.rs` and `src/rules/resolution_tests.rs`; implementations are in `src/model.rs`, `src/storage.rs`, and `src/snapshots/mod.rs`.
- Do not turn presence, configuration, or synthetic test approval into a runtime-performance assertion. `src/model.rs` separates evidence kinds, and `src/rules/tests.rs` and `src/advice/tests.rs` enforce conservative recommendation publication.

## Module Design

**Exports:**
- `src/lib.rs` exposes domain subsystems as public modules; `src/main.rs` and `src/bin/gsadvisor.rs` share the CLI implementation in `src/cli/mod.rs`.
- Keep concrete implementation modules private and re-export the supported surface from the subsystem facade. `src/advice/mod.rs` exposes models/presentation while declarations are `pub(crate)`; `src/collection/mod.rs` keeps adapters and host I/O private.
- Restrict raw-data access to the crate. `src/privacy.rs` exposes raw path accessors only as `pub(crate)` and provides redacted public traits instead.
- Use `#[cfg(test)] mod tests;` for internal tests and `#[path = "..."]` when dividing one test module into focused suites; see `src/rules.rs`, `src/rules/tests.rs`, and `src/collection/tests.rs`.

**Barrel Files:**
- The Rust equivalent is the `mod.rs` facade, not a separate `index` module. Follow the actual export pattern in `src/snapshots/mod.rs`:

```rust
mod compare;
mod model;
mod store;
pub use compare::{compare, comparison_text};
pub use model::*;
pub use store::Store;
```

- Keep model/serialization definitions in the subsystem's `model.rs`, rendering in its presentation module, and implementation details behind the facade, as in `src/advice/model.rs`, `src/advice/presentation.rs`, and `src/advice/mod.rs`.

---

*Convention analysis: 2026-11-01*
