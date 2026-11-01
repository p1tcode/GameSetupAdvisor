---
last_mapped_commit: 9cd31f3e025f935100b98921f4980e66073b076a
last_mapped_at: 2026-11-01
---
# Codebase Structure

**Analysis Date:** 2026-11-01

## Directory Layout

```text
GameSetupAdvisor/
├── Cargo.toml / Cargo.lock       # One application/library package, two CLI binaries
├── rust-toolchain.toml           # Pinned Rust toolchain/components
├── .cargo/config.toml            # Shared check/lint/test/doc aliases
├── .github/workflows/ci.yml      # Validation and dependency-check jobs
├── .planning/codebase/           # Generated GSD reference documents
├── src/
│   ├── lib.rs                   # Public library module surface
│   ├── main.rs                  # gamesetupadvisor entry wrapper
│   ├── bin/gsadvisor.rs          # Alias entry wrapper using the same CLI module
│   ├── cli/                     # Clap dispatch and snapshot subcommands
│   ├── model.rs                 # Shared facts, settings and manual report DTOs
│   ├── launch.rs / versions.rs  # Input normalization and version/revision types
│   ├── catalog.rs               # Embedded settings catalog validation
│   ├── rules.rs                 # Pure setting assessment
│   ├── rules/                   # Conflict resolution and rule-focused tests
│   ├── reports.rs               # Manual-report text/JSON/schema and shared formatting
│   ├── privacy.rs               # Redacted PrivatePath type
│   ├── storage.rs               # Private, create-only manual registrations
│   ├── advice/                  # Advice catalog, evaluation, DTOs and presentation
│   ├── collection/              # Discovery, host boundary, adapters and automatic reports
│   ├── guard/                   # Process scanner and collection admission state machine
│   ├── inspection/              # Selected-file access, worker, PE parser and DTOs
│   │   ├── files/               # File-boundary tests for files.rs
│   │   ├── pe/                  # PE import parsing helper
│   │   ├── reader/              # Bounded-reader tests for reader.rs
│   │   └── worker/              # Worker supervision/protocol tests for worker.rs
│   └── snapshots/               # Immutable captures, storage, comparison, reassessment
├── data/
│   ├── settings/catalog.toml    # Settings rules, sources and runner artifact references
│   ├── components/dxvk-nvapi.toml # Offline release-artifact and feature reference
│   └── knowledge/advice.toml    # Advice candidates, sources and comparable cases
├── tests/
│   ├── *_contract.rs            # Public CLI/library/schema/report contracts
│   ├── support/mod.rs           # Shared manual-report fixture builder
│   ├── fixtures/                # Synthetic launcher, manual-input and PE data
│   └── golden/                  # Checked-in text/JSON expected output
├── schemas/                     # Checked-in versioned JSON Schemas
├── examples/update_contracts.rs # Explicit manual-report schema/golden regeneration
├── scripts/                     # Validation, smoke checks and fixture/schema generators
├── fuzz/                        # Separate cargo-fuzz workspace and PE target
├── docs/                        # Implemented contracts, decisions, sources and proposals
│   └── superpowers/specs/       # Design-for-approval document, not implementation
├── README.md / CONTRIBUTING.md  # Usage, scope and contributor constraints
├── PLAN.md                      # Product/phase plan; verify claims against source
├── deny.toml / .editorconfig    # Dependency policy and editor defaults
├── LICENSE                      # Project license
├── .serena/                     # Ignored local tooling state; not application code
└── target/                      # Ignored build output; not source
```

The root package is not split into application workspace members. `fuzz/Cargo.toml` declares its own workspace and depends on the root library by path. Runtime state is outside the repository in tool-owned XDG locations (`Cargo.toml`, `fuzz/Cargo.toml`, `src/storage.rs`, `src/snapshots/store.rs`).

## Directory Purposes

**`src/cli/` and binary wrappers:**
- Purpose: User-interface orchestration only; keep reusable behavior in the library.
- Contains: Shared argument grammar and command dispatch, plus history subcommands.
- Key files: `src/main.rs`, `src/bin/gsadvisor.rs`, `src/cli/mod.rs`, `src/cli/snapshots.rs`.
- The alias uses `#[path = "../cli/mod.rs"]`; do not create a second CLI implementation (`src/bin/gsadvisor.rs`).

**Root library modules and `src/rules/`:**
- Purpose: Shared domain contracts, manual normalization/assessment, privacy and registration storage.
- Contains: Typed facts, enums, catalog validation, deterministic rule evaluation, resolution and manual report rendering.
- Key files: `src/lib.rs`, `src/model.rs`, `src/launch.rs`, `src/versions.rs`, `src/catalog.rs`, `src/rules.rs`, `src/rules/resolution.rs`, `src/reports.rs`, `src/privacy.rs`, `src/storage.rs`.
- `src/rules.rs` is the module root; `src/rules/` contains its submodules rather than a competing `mod.rs`.

**`src/collection/`:**
- Purpose: Discover supported launcher instances and collect one game's configuration/static evidence through a bounded read-only boundary.
- Contains: Orchestration, adapter dispatch, normalized capture DTOs, launcher parsers, game-specific readers and automatic presentation.
- Key files: `src/collection/mod.rs`, `src/collection/model.rs`, `src/collection/io.rs`, `src/collection/adapters.rs`, `src/collection/discovery.rs`, `src/collection/presentation.rs`.

| Collection concern | Source locations |
|---|---|
| Public discovery/analysis APIs and final report assembly | `src/collection/mod.rs` |
| Public models, private game handle and coverage vocabulary | `src/collection/model.rs` |
| Host capability, descriptor-safe reads, budgets and stability checks | `src/collection/io.rs` |
| Native/Flatpak roots, index discovery and public game keys | `src/collection/discovery.rs` |
| Per-instance auto/enabled/disabled policy persistence | `src/collection/policy.rs` |
| Launcher-specific configuration and precedence | `src/collection/adapters.rs` |
| Bounded JSON, KeyValues/VDF and mapping-only YAML subsets | `src/collection/formats.rs` |
| Steam appinfo and selected compatibility/runtime identity | `src/collection/appinfo.rs`, `src/collection/steam.rs`, `src/collection/steam_execution.rs` |
| Read-only in-memory Lutris library-index projection | `src/collection/lutris_library.rs` |
| Wrapper/launch-chain parsing and GOverlay fgmod declarations | `src/collection/chain.rs`, `src/collection/fgmod.rs` |
| Selected configuration files for tools | `src/collection/tools.rs` |
| Saved game declarations | `src/collection/cs2.rs`, `src/collection/space_marine_2.rs` |
| Kernel/session/GPU/driver/Vulkan-manifest observations | `src/collection/system.rs` |
| Runner script/metadata and exact bundled component identity | `src/collection/runner.rs` |
| Bounded game/prefix/runner PE candidate selection | `src/collection/selection.rs` |
| Embedded NVAPI artifact matching and feature context | `src/collection/nvapi.rs` |

**`src/guard/` and `src/inspection/`:**
- Purpose: Separate collection admission and untrusted binary parsing from assessment.
- Contains: Polling state machine, `/proc` scanner, safe file selection, worker entry/supervision, bounded reader, PE import/export/version parsing and evidence DTOs.
- Key files: `src/guard/mod.rs`, `src/guard/procfs.rs`, `src/inspection/mod.rs`, `src/inspection/files.rs`, `src/inspection/worker.rs`, `src/inspection/reader.rs`, `src/inspection/pe.rs`, `src/inspection/pe/imports.rs`, `src/inspection/model.rs`.
- Worker entry is a hidden self-execution mode, not a separate worker binary target (`src/cli/mod.rs:27`, `src/inspection/worker.rs:23`, `Cargo.toml`).

**`src/advice/`:**
- Purpose: Pure source-scoped advice evaluation over automatic captures, with explicit approval and evidence gates.
- Contains: Embedded catalog loading, allowlisted tuning declarations, typed findings/actions/cases, evaluation and text output.
- Key files: `src/advice/mod.rs`, `src/advice/catalog.rs`, `src/advice/declarations.rs`, `src/advice/model.rs`, `src/advice/presentation.rs`, `src/advice/tests.rs`.
- Do not mistake the four embedded draft candidates for a general remote-knowledge engine (`data/knowledge/advice.toml`, `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md`).

**`src/snapshots/`:**
- Purpose: Immutable automatic-assessment captures and offline history operations.
- Contains: Capture IDs/DTOs, canonical hashes, private storage, semantic comparisons and reassessment with embedded knowledge.
- Key files: `src/snapshots/mod.rs`, `src/snapshots/model.rs`, `src/snapshots/store.rs`, `src/snapshots/compare.rs`, `src/snapshots/tests.rs`.
- Keep experience marks separate from immutable snapshot records and from rule-review status (`src/snapshots/store.rs`).

**`data/`:**
- Purpose: Versioned embedded knowledge, not runtime mutable storage.
- Contains: Three TOML datasets loaded by Rust `include_str!`.
- Key files: `data/settings/catalog.toml` → `src/catalog.rs`; `data/components/dxvk-nvapi.toml` → `src/collection/nvapi.rs`; `data/knowledge/advice.toml` → `src/advice/catalog.rs`.
- Data records require matching evaluator/validation support; adding TOML does not automatically create a new evaluator or grant human approval (`src/catalog.rs`, `src/advice/catalog.rs`).

**`tests/`, `schemas/`, and `fuzz/`:**
- Purpose: Protect observable contracts, parser boundaries and deterministic behavior.
- Contains: Integration contract tests, shared fixtures, golden outputs, exported schemas and one PE fuzz target.
- Key files: `tests/cli_contract.rs`, `tests/core_contract.rs`, `tests/report_contract.rs`, `tests/collection_contract.rs`, `tests/history_contract.rs`, `tests/inspection_contract.rs`, `tests/pe_contract.rs`, `tests/support/mod.rs`, `fuzz/fuzz_targets/pe.rs`.
- Module-private tests also live under `src/`; do not assume all tests are in `tests/` (`src/collection/tests.rs`, `src/rules/tests.rs`, `src/guard/tests.rs`, `src/inspection/worker/tests.rs`).

**`scripts/`, `.cargo/`, and `.github/`:**
- Purpose: Shared local/CI validation and explicit artifact regeneration.
- Contains: Python smoke checks/generators, a shell developer launcher, Cargo aliases and GitHub Actions jobs.
- Key files: `scripts/validate.py`, `scripts/dev.sh`, `scripts/check_unprivileged.py`, `scripts/check_settings.py`, `scripts/check_inspection.py`, `scripts/check_collection.py`, `scripts/generate_pe_fixtures.py`, `scripts/generate_schemas.py`, `.cargo/config.toml`, `.github/workflows/ci.yml`.
- Use `python3 scripts/validate.py` as the shared gate. It does not imply product network access; dependency checking/tool installation are development concerns (`scripts/validate.py`, `docs/development.md`).

**`docs/` and root guidance:**
- Purpose: Explain implemented scope/contracts, source provenance, engineering decisions and separately labelled proposals.
- Contains: Usage/coverage guides, collection/inspection/history details, source registers and a design-for-approval document.
- Key files: `CONTRIBUTING.md`, `README.md`, `docs/usage.md`, `docs/coverage.md`, `docs/decisions.md`, `docs/sources.md`, `docs/process-guard.md`, `docs/phase3.md`, `docs/history.md`, `docs/rule-resolution.md`, `docs/advice.md`.
- Treat `PLAN.md` and `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md` as planning material. Verify implemented behavior in the corresponding Rust modules; no remote-knowledge/cache subsystem is present in `src/lib.rs`.
- No project-local `AGENTS.md`, `CLAUDE.md` or skill index is detected; contributor constraints are in `CONTRIBUTING.md`.

## Key File Locations

**Entry Points:**
- `src/main.rs`: Full-name CLI binary.
- `src/bin/gsadvisor.rs`: Short-name binary sharing `src/cli/mod.rs`.
- `src/lib.rs`: Public module exports and stable tool/build identifiers.
- `src/cli/mod.rs`: Command declarations, dispatch and hidden worker interception.
- `src/inspection/worker.rs`: Internal worker entry and parent supervision.
- `scripts/dev.sh`: Developer validation-then-launch entry.

**Configuration:**
- `Cargo.toml`, `Cargo.lock`: Package/bin targets, dependencies, lint policy and locked resolution.
- `rust-toolchain.toml`: Toolchain pin and installed components.
- `.cargo/config.toml`: Format/check/lint/test/documentation aliases.
- `.editorconfig`: Repository editor conventions.
- `deny.toml`, `fuzz/deny.exceptions.toml`: Dependency policy and fuzz exception documentation/configuration.
- `.github/workflows/ci.yml`: CI groups invoking `scripts/validate.py`.
- `src/collection/policy.rs`: Runtime integration-policy implementation; policies are not stored in repository configuration.

**Core Logic:**
- `src/collection/mod.rs`: Automatic workflow and guard lifetime.
- `src/collection/adapters.rs`: Supported launcher configuration projection.
- `src/model.rs`: Cross-feature facts and assessment types.
- `src/rules.rs`, `src/rules/resolution.rs`: Rule decisions and same-setting conflict handling.
- `src/advice/mod.rs`: Advice evaluation/review gates; `src/advice/model.rs`: exported action/finding contract.
- `src/guard/mod.rs`, `src/inspection/worker.rs`: Collection/inspection safety boundaries.
- `src/snapshots/mod.rs`, `src/snapshots/compare.rs`, `src/snapshots/store.rs`: Offline history and immutable storage.

**Testing:**
- `src/collection/tests.rs`: In-memory `Host` fixture, adapter integration and shared helpers.
- `src/collection/cs2_tests.rs`, `src/collection/native_tests.rs`, `src/collection/recommendation_tests.rs`, `src/collection/nvapi_tests.rs`, `src/collection/appinfo_tests.rs`: Specialized collection/evaluation coverage.
- `src/rules/tests.rs`, `src/rules/resolution_tests.rs`, `src/rules/saved_frame_generation_tests.rs`: Rule behavior, review gating and conflicts.
- `src/guard/tests.rs`, `src/inspection/files/tests.rs`, `src/inspection/reader/tests.rs`, `src/inspection/worker/tests.rs`: Trust-boundary tests.
- `src/advice/tests.rs`, `src/snapshots/tests.rs`: Advice and history behaviors.
- `tests/*_contract.rs`: External library/CLI/schema contracts; `tests/fixtures/`: synthetic inputs; `tests/golden/`: expected outputs.
- `fuzz/fuzz_targets/pe.rs`: Byte-oriented PE parser fuzz harness.

## Naming Conventions

**Files:**
- Use snake_case Rust module files: `src/collection/steam_execution.rs`, `src/collection/space_marine_2.rs`, `src/rules/resolution.rs`.
- Use `mod.rs` as a directory module facade when the subsystem follows that layout: `src/collection/mod.rs`, `src/advice/mod.rs`, `src/snapshots/mod.rs`. Retain file-root layouts where present, such as `src/rules.rs` and `src/inspection/pe.rs`.
- Use `model.rs` for subsystem DTOs and `presentation.rs` for human-readable formatting (`src/collection/model.rs`, `src/advice/presentation.rs`).
- Use `tests.rs`, topic-specific `_tests.rs`, or nested `tests.rs` for module-private tests; use `_contract.rs` for integration contracts (`src/collection/cs2_tests.rs`, `src/inspection/worker/tests.rs`, `tests/history_contract.rs`).
- Version exported schemas with lowercase hyphenated names such as `schemas/automatic-v2.json` and `schemas/comparison-v1.json`.
- Use concise lowercase/hyphenated documentation and golden filenames (`docs/native-linux.md`, `tests/golden/snapshot-comparison.txt`); GSD maps use uppercase names in `.planning/codebase/`.

**Directories:**
- Group code by responsibility, not by framework: `src/collection/`, `src/guard/`, `src/inspection/`, `src/advice/`, `src/snapshots/`.
- Group synthetic launcher fixtures by launcher and, where supported, format version (`tests/fixtures/faugus/2.5.4/`, `tests/fixtures/heroic/2.22.4/`).
- Keep knowledge under its domain: `data/settings/`, `data/components/`, `data/knowledge/`.
- Preserve explicit public/crate-private re-exports in facades rather than exposing all implementation files (`src/collection/mod.rs`, `src/advice/mod.rs`, `src/snapshots/mod.rs`).

## Where to Add New Code

**New Feature:**
- Primary code: Put deterministic behavior in the relevant library subsystem; keep command/flag wiring in `src/cli/mod.rs` or `src/cli/snapshots.rs`. Export a new public subsystem through `src/lib.rs` only when it needs a library API.
- Tests: Add module-private tests next to the behavior and public-interface coverage in the matching `tests/*_contract.rs`. Use `tests/support/mod.rs` and `tests/fixtures/` for shared synthetic data.
- Constraints: Apply English naming, source/review provenance, no game/launcher writes and synthetic test inputs from `CONTRIBUTING.md`.

**New Launcher or Collection Capability:**
- Instance/root/index support: Extend `src/collection/discovery.rs` and its `INSTANCE_IDS`; update vocabulary in `src/collection/model.rs` and configuration dispatch in `src/collection/adapters.rs`.
- Read boundary: Implement reads through `Host`/`Collector` in `src/collection/io.rs` and `src/collection/adapters.rs`. Do not add direct shell execution, network access or writable host handles to adapters.
- Format support: Extend a bounded parser in `src/collection/formats.rs` or a dedicated format module such as `src/collection/appinfo.rs` / `src/collection/lutris_library.rs`.
- Game/tool support: Follow the focused `parse`/`collect` pattern in `src/collection/cs2.rs` or `src/collection/space_marine_2.rs`; wire execution under the existing guard in `src/collection/mod.rs`.
- Tests/documentation: Extend `src/collection/tests.rs` or its topic test modules, add invented fixtures under `tests/fixtures/`, and update `docs/coverage.md`, `docs/sources.md` and the relevant scope guide.

**New Rule, Reference Artifact or Advice Candidate:**
- Settings: Put source/rule/artifact metadata in `data/settings/catalog.toml`, validation/evaluator selection in `src/catalog.rs`, decisions in `src/rules.rs`, and conflict behavior in `src/rules/resolution.rs`.
- Advice: Put candidate/case metadata in `data/knowledge/advice.toml`, validation/evaluator vocabulary in `src/advice/catalog.rs`, and pure evaluation in `src/advice/mod.rs`. Use `src/advice/model.rs` for typed findings/actions.
- NVAPI reference: Extend `data/components/dxvk-nvapi.toml` and matching validation/assessment in `src/collection/nvapi.rs`.
- Tests: Use `src/rules/tests.rs`, `src/rules/resolution_tests.rs`, `src/advice/tests.rs` or `src/collection/nvapi_tests.rs`. Keep new candidates draft until a real review record exists; passing tests does not approve a rule (`CONTRIBUTING.md`).

**New Inspection/Guard Behavior:**
- Implementation: Keep process matching/visibility in `src/guard/procfs.rs` and admission state in `src/guard/mod.rs`; keep safe path handling in `src/inspection/files.rs` and parser logic in `src/inspection/pe.rs` / `src/inspection/pe/imports.rs`.
- Budgets/protocol: Update `src/inspection/reader.rs`, `src/inspection/worker.rs` and `src/inspection/model.rs` together when their contracts change.
- Tests: Pair changes with guard/file/reader/worker tests and `tests/pe_contract.rs` / `tests/inspection_contract.rs`; extend `fuzz/fuzz_targets/pe.rs` where applicable. Do not execute inspected content.

**New Component/Module:**
- Implementation: Follow the owning subsystem's existing facade and visibility conventions (`src/collection/mod.rs`, `src/advice/mod.rs`, `src/snapshots/mod.rs`). Avoid moving CLI-specific decisions into `src/lib.rs` or domain code.
- Report/history fields: Update the owning `model.rs`, relevant presentation, schema contracts, and semantic history projection in `src/snapshots/compare.rs`. A new report field is not automatically included in comparison.
- Persistence: Keep application-owned writes in `src/storage.rs`, `src/collection/policy.rs` or `src/snapshots/store.rs`. Distinguish create-only registrations, atomic mutable policy/marks, and immutable captures.

**Utilities:**
- Shared helpers: Reuse `src/launch.rs` for literal tokenization, `src/versions.rs` for version/revision identity, `src/privacy.rs` for private paths, and `src/reports.rs` for shared report wording/formatting.
- Collection-only helpers: Keep format parsing in `src/collection/formats.rs` and common read/provenance behavior in `src/collection/adapters.rs`; there is no generic `utils` directory.

**Contract and Fixture Updates:**
- Change Rust DTOs first, then intentionally regenerate/review the exported schema files with `scripts/generate_schemas.py` against a freshly built CLI. It writes seven emitted schema variants, not `schemas/automatic-v1.json`.
- Use `examples/update_contracts.rs` for `schemas/report-v1.json` and `tests/golden/manual.json` / `tests/golden/manual.txt` only; it is not an all-contract generator.
- Use `scripts/generate_pe_fixtures.py` for synthetic PE inputs and its `--check` mode for reproducibility. Tests must not rewrite reviewed outputs (`CONTRIBUTING.md`, `scripts/validate.py`).
- Networking, remote knowledge packs and cache placement require an explicit implementation design; do not create assumed modules based only on `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md`.

## Special Directories

**`schemas/`:**
- Purpose: Versioned serialized-report contracts; `schemas/automatic-v2.json` is emitted by the automatic API, while `schemas/automatic-v1.json` is checked in but not emitted by `scripts/generate_schemas.py`.
- Generated: Yes, through explicit schema generation from Rust DTOs (`scripts/generate_schemas.py`, `examples/update_contracts.rs`).
- Committed: Yes; contract tests compare generated schema values to checked-in files (`tests/collection_contract.rs`, `tests/history_contract.rs`).

**`tests/fixtures/` and `tests/golden/`:**
- Purpose: Invented test inputs and reviewed expected output (`tests/fixtures/README.md`, `tests/report_contract.rs`).
- Generated: Mixed; PE fixtures and manual-report goldens have explicit generators, while launcher fixtures are authored synthetic data (`scripts/generate_pe_fixtures.py`, `examples/update_contracts.rs`).
- Committed: Yes. Do not substitute real user installations/configuration.

**`data/`:**
- Purpose: Build-embedded rule/source/artifact datasets (`src/catalog.rs`, `src/advice/catalog.rs`, `src/collection/nvapi.rs`).
- Generated: No generator is detected for the TOML knowledge catalogs.
- Committed: Yes. This is not an XDG cache or user-data directory.

**`fuzz/`:**
- Purpose: Independent fuzz workspace, manifest/lockfile and PE harness (`fuzz/Cargo.toml`, `fuzz/Cargo.lock`, `fuzz/fuzz_targets/pe.rs`).
- Generated: Harness/configuration are source; corpus/artifacts/coverage/build outputs are generated.
- Committed: Workspace source/configuration yes; `fuzz/target/`, `fuzz/artifacts/`, `fuzz/corpus/` and `fuzz/coverage/` are ignored by `.gitignore`.

**`target/` and `.serena/`:**
- Purpose: Build products and local analysis-tool state, respectively (`.gitignore`).
- Generated: Yes; neither is application source.
- Committed: No; both are ignored by `.gitignore` and excluded from this map's source exploration.

**`.planning/codebase/`:**
- Purpose: GSD analysis references, including `.planning/codebase/ARCHITECTURE.md` and `.planning/codebase/STRUCTURE.md`.
- Generated: Yes, analysis documents rather than runtime artifacts.
- Committed: No tracked planning files are present in the scanned file inventory; publication/commits belong to the orchestrator.

**Runtime XDG directories (outside the repository):**
- Purpose: Private registrations and policies under `$XDG_CONFIG_HOME/gamesetupadvisor`, snapshots under `$XDG_DATA_HOME/gamesetupadvisor/snapshots`, and experience marks under `$XDG_STATE_HOME/gamesetupadvisor/snapshot-marks` (`src/storage.rs:35`, `src/collection/policy.rs`, `src/snapshots/store.rs:29`).
- Generated: Only by the corresponding explicit write commands.
- Committed: No. Never place real runtime state or private launcher paths in repository fixtures (`CONTRIBUTING.md`, `src/privacy.rs`).

---

*Structure analysis: 2026-11-01*
