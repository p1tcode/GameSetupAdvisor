---
last_mapped_commit: 9cd31f3e025f935100b98921f4980e66073b076a
last_mapped_at: 2026-11-01
---
<!-- refreshed: 2026-11-01 -->
# Architecture

**Analysis Date:** 2026-11-01

## System Overview

GameSetupAdvisor is a local, unprivileged Rust CLI for read-only, per-game Linux setup assessment. The application is one library crate with two equivalent CLI binaries, not a server or a multi-service system (`Cargo.toml`, `src/lib.rs`, `src/main.rs`, `src/bin/gsadvisor.rs`).

| Stage | Implemented components | Boundary/output |
|---|---|---|
| Command entry | `src/main.rs`, `src/bin/gsadvisor.rs` → `src/cli/mod.rs` | Parse commands, select workflow, emit text/JSON and exit status |
| Automatic workflow | `src/collection/mod.rs` → discovery and launcher adapters | Discover identities, then collect one selected game's configuration and static evidence |
| Read boundary | `src/collection/io.rs`, `src/guard/mod.rs`, `src/guard/procfs.rs` | Bounded read-only host access; selected-game process monitoring |
| Binary inspection | `src/inspection/files.rs` → `src/inspection/worker.rs` → `src/inspection/pe.rs` | Re-execute the tool with an already-open file; return validated static PE evidence |
| Deterministic assessment | `src/rules.rs`, `src/rules/resolution.rs`, `src/collection/nvapi.rs`, `src/advice/mod.rs` | Evaluate captured facts against embedded, source-labelled knowledge |
| Presentation | `src/reports.rs`, `src/collection/presentation.rs`, `src/advice/presentation.rs` | Redacted reports; coverage gaps remain explicit |
| Explicit persistence | `src/storage.rs`, `src/collection/policy.rs`, `src/snapshots/store.rs` | Tool-owned XDG registration, policy, snapshot and user-mark files only |

**Primary flow:** CLI → discover/select → guarded collection → static inspection → pure assessment → redacted report. `snapshot save` adds explicit persistence; ordinary `analyze` does not save a report (`src/cli/mod.rs:232`, `src/cli/snapshots.rs:60`).

**Implemented versus design-only:**
- Embedded knowledge is loaded with `include_str!` from `data/settings/catalog.toml`, `data/components/dxvk-nvapi.toml`, and `data/knowledge/advice.toml`; the loaders are `src/catalog.rs`, `src/collection/nvapi.rs`, and `src/advice/catalog.rs`.
- The settings catalog contains four draft rules covering three setting IDs. The advice catalog contains four draft candidates; `--preview-advice` exposes proposed actions without approving them (`data/settings/catalog.toml`, `data/knowledge/advice.toml`, `src/rules.rs:132`, `src/advice/mod.rs:381`).
- Version-aware remote knowledge retrieval, definition packs, an XDG knowledge cache, `--offline`, and whole-setup impact prioritization are proposed design, not implemented subsystems. Do not treat `PLAN.md` or `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md` as evidence that those features exist; check the command surface in `src/cli/mod.rs` and modules in `src/lib.rs`.
- Native-Linux platform/runtime reporting exists, but ELF/script inspection does not. Native selections bypass PE collection and Windows compatibility-setting assessment (`src/collection/steam_execution.rs`, `src/collection/selection.rs:55`, `src/collection/mod.rs:182`).

## Component Responsibilities

| Component | Responsibility | File |
|---|---|---|
| Shared CLI | Command grammar, manual input parsing, workflow dispatch, output and exit-code mapping | `src/cli/mod.rs` |
| History CLI | Save/list/show/compare/mark/reassess command wiring | `src/cli/snapshots.rs` |
| Domain vocabulary | Provenance-bearing facts, settings, registrations, assessments and report contracts | `src/model.rs` |
| Input normalization | Non-shell launch grammar; known environment values; conservative version/revision handling | `src/launch.rs`, `src/versions.rs` |
| Discovery | Native/Flatpak launcher instances, policies, bounded indexes, public game keys | `src/collection/discovery.rs`, `src/collection/policy.rs` |
| Collection coordinator | One selected-game guard, adapter sequencing, evidence aggregation and report assembly | `src/collection/mod.rs` |
| Launcher adapters | Convert supported Steam/Faugus/Lutris/Heroic configurations into a common `Configuration` | `src/collection/adapters.rs` |
| Specialized collectors | Steam execution/runtime identity, game saved settings, wrappers/tools, system data and runner artifacts | `src/collection/steam.rs`, `src/collection/steam_execution.rs`, `src/collection/cs2.rs`, `src/collection/space_marine_2.rs`, `src/collection/fgmod.rs`, `src/collection/tools.rs`, `src/collection/system.rs`, `src/collection/runner.rs` |
| Host capability | Filesystem reads/listing/root resolution, budgets, stability checks and guard admission | `src/collection/io.rs` |
| Process guard | Preflight/monitoring state machine, same-user process classification, cancellation | `src/guard/mod.rs`, `src/guard/procfs.rs` |
| Static inspection | Safe file selection, resource-limited worker protocol, bounded PE parsing and hashing | `src/inspection/mod.rs`, `src/inspection/files.rs`, `src/inspection/worker.rs`, `src/inspection/pe.rs`, `src/inspection/reader.rs` |
| Settings engine | Human-review/applicability gates, setting evaluation, conflict resolution and interrupted-collection withholding | `src/catalog.rs`, `src/rules.rs`, `src/rules/resolution.rs` |
| NVAPI assessment | Exact release-artifact matching and scoped feature/prerequisite information | `src/collection/nvapi.rs`, `data/components/dxvk-nvapi.toml` |
| Advice engine | Source-scoped findings, draft/conditional/recommended states, manual actions, rollback and comparable cases | `src/advice/mod.rs`, `src/advice/model.rs`, `src/advice/catalog.rs` |
| Privacy | Prevent raw installation paths from appearing in shareable serialization or debugging | `src/privacy.rs`, `src/collection/model.rs` |
| Local persistence/history | Create-only registrations; immutable captures; separate experience marks; offline comparison/reassessment | `src/storage.rs`, `src/snapshots/store.rs`, `src/snapshots/compare.rs`, `src/snapshots/mod.rs` |

## Pattern Overview

**Overall:** A modular monolith with a functional assessment core, imperative host/persistence boundaries, and an isolated inspection subprocess (`src/lib.rs`, `src/rules.rs`, `src/collection/io.rs`, `src/inspection/worker.rs`).

**Key Characteristics:**
- Keep the core independent of CLI parsing and live host collection. `rules::assess` consumes a `Registration`; it does not discover games or read their files (`CONTRIBUTING.md:13`, `src/rules.rs:10`).
- Represent evidence and uncertainty explicitly. `Fact<T>` separates value, origin and evidence kind; an included DLL, configured setting and historically observed behavior are different claims (`src/model.rs:198`).
- Use capability-oriented injection for collection: generic collectors depend on `Host`, while production supplies `ReadOnly` and tests supply `Memory` (`src/collection/io.rs:35`, `src/collection/adapters.rs:37`, `src/collection/tests.rs:20`).
- Keep detection separate from approval. Source metadata and exact artifact matches do not authorize recommendations without the applicable human-review record (`src/catalog.rs:73`, `src/rules.rs:132`, `src/advice/mod.rs:381`).
- Persist/export versioned DTOs with explicit envelopes, unknown-field rejection, stable vocabulary and checked-in schemas (`src/model.rs`, `src/collection/model.rs`, `src/snapshots/model.rs`, `tests/collection_contract.rs`).

## Layers

**CLI/application entry:**
- Purpose: Translate user commands into library operations; control presentation and process exit.
- Location: `src/cli/mod.rs`, `src/cli/snapshots.rs`.
- Contains: Clap builders, dispatch, manual argument conversion and stdout/stderr handling.
- Depends on: Public library APIs from `src/lib.rs`; both binary entry points include the same CLI module.
- Used by: `src/main.rs`, `src/bin/gsadvisor.rs`. Do not import CLI code into the library.

**Domain and pure evaluation:**
- Purpose: Normalize supplied facts and derive explainable, conservative assessments without host I/O.
- Location: `src/model.rs`, `src/launch.rs`, `src/versions.rs`, `src/catalog.rs`, `src/rules.rs`, `src/rules/resolution.rs`, `src/advice/`.
- Contains: Typed facts, value domains, source/review metadata, rule evaluators, conflict resolution and advice actions.
- Depends on: Embedded TOML knowledge, serialization, hashes and domain types; `src/catalog.rs` also references inspection artifact types, and advice accepts the collection report DTO.
- Used by: Automatic analysis, manual `check`, and offline snapshot reassessment (`src/collection/mod.rs`, `src/cli/mod.rs`, `src/snapshots/mod.rs`).

**Discovery and configuration adapters:**
- Purpose: Read supported launcher/index/configuration formats and project only allowed facts.
- Location: `src/collection/`.
- Contains: `Paths`, `Game`, `Collector`, `Configuration`, parsers, specialized collectors and automatic binary selection.
- Depends on: `Host` for read operations, the guard for selected-game collection, and inspection for binary evidence (`src/collection/io.rs`, `src/collection/selection.rs`).
- Used by: `discover`, `analyze`, and `snapshot save` through `src/collection/mod.rs`. Discovery uses an unguarded read boundary for identity/index metadata; analysis uses a guarded one.

**Guard and inspection:**
- Purpose: Admit collection only with sufficient stopped-game insight; contain parsing of untrusted PE files.
- Location: `src/guard/`, `src/inspection/`.
- Contains: `/proc` scanner, state machine, descriptor-relative file access, worker lifecycle, packet validation and bounded parser/cache.
- Depends on: Linux process/filesystem APIs and the tool's own executable, not execution of game binaries (`src/guard/procfs.rs`, `src/inspection/worker.rs`).
- Used by: `inspect` and automatic binary selection (`src/inspection/mod.rs`, `src/collection/selection.rs`).

**Presentation and local persistence:**
- Purpose: Render shareable output and implement explicit tool-owned writes.
- Location: `src/reports.rs`, `src/collection/presentation.rs`, `src/advice/presentation.rs`, `src/storage.rs`, `src/collection/policy.rs`, `src/snapshots/`.
- Contains: Text formatting, JSON/schema APIs, private registration envelopes, canonical snapshots, comparisons and user marks.
- Depends on: Typed reports, filesystem-safe storage primitives and pure reassessment APIs.
- Used by: CLI commands. Do not give collectors write access or make ordinary assessment mutate launcher configuration (`src/cli/mod.rs`, `CONTRIBUTING.md`).

## Data Flow

### Primary Request Path

1. Either binary calls `cli::run`; normal arguments go through Clap, while the internal worker flag is intercepted separately (`src/main.rs:3`, `src/bin/gsadvisor.rs:4`, `src/cli/mod.rs:27`).
2. `analyze GAME` calls `collection::discover`, then matches the exact public game key. Discovery reads enabled launcher indexes and adds local registrations; private paths remain on `Game`, not `GameSummary` (`src/cli/mod.rs:232`, `src/collection/mod.rs:40`, `src/collection/model.rs:97`).
3. `collection::analyze` resolves the installation root, rejects `/`, starts the selected-game guard, and delegates to `analyze_guarded` (`src/collection/mod.rs:109`).
4. `analyze_guarded` creates `ReadOnly::new(Some(guard))` and `Collector`, rechecks installation identity, then collects launcher configuration, system details, tools and game-specific declarations (`src/collection/mod.rs:122`, `src/collection/adapters.rs:211`).
5. `selection::collect` chooses bounded game/prefix/runner PE candidates and calls the shared inspection pipeline. Native-Linux selections instead record an explicit unimplemented-inspection gap (`src/collection/selection.rs:49`, `src/collection/selection.rs:248`).
6. The guard finishes, coverage is recorded, `rules::assess` evaluates normalized facts, and NVAPI evidence is assessed. Interrupted captures withhold setting recommendations; native scope removes Windows-only setting results (`src/collection/mod.rs:169`, `src/collection/mod.rs:213`).
7. An automatic-v2 report is assembled, including provenance, binary evidence, coverage and knowledge hashes; `advice::assess` adds review-gated findings (`src/collection/mod.rs:228`, `src/collection/mod.rs:262`, `src/advice/mod.rs:381`).
8. The CLI optionally recalculates draft previews, then renders JSON or text and maps status to exit code. Successful monitoring still yields partial automatic coverage; it is not proof of runtime use (`src/cli/mod.rs:241`, `src/collection/mod.rs:170`, `src/collection/presentation.rs:118`).

### Static Inspection Worker

1. Manual `inspect` validates 1–32 relative selections; automatic selection supplies its own bounded candidates. Both converge on `inspection::collect_file` (`src/inspection/mod.rs:15`, `src/inspection/mod.rs:81`, `src/collection/selection.rs:268`).
2. The parent opens a selected file under guard admission, records identity, and passes the read-only descriptor as stdin to a re-execution of itself (`src/inspection/files.rs`, `src/inspection/worker.rs:157`).
3. The worker validates parent identity, clears inherited environment via the parent command, applies no-new-privileges/resource limits, hashes the file, parses PE data, and repeats identity/hash checks (`src/inspection/worker.rs:27`, `src/inspection/worker.rs:69`, `src/inspection/worker.rs:133`).
4. Parent supervision enforces wall time/output limits and cancellation, validates the JSON packet against expected identity, then reopens the selected path to detect replacement. Failure becomes a `FileIssue`, not untrusted worker diagnostics (`src/inspection/worker.rs:174`, `src/inspection/worker.rs:222`, `src/inspection/mod.rs:87`).

### Manual Stored-Fact Assessment

1. `register` validates IDs and an absolute private path, parses explicitly supplied launch/environment declarations, and saves a create-only registration. Registration performs no stat/read of the game installation (`src/cli/mod.rs:367`, `src/storage.rs:51`).
2. `check` loads the selected game/profile and invokes `rules::assess`; it does not collect launcher, system or game state (`src/cli/mod.rs:344`, `src/rules.rs:15`).
3. Manual reports use `src/reports.rs`. `inspect` results are a separate envelope and are not merged into registrations or subsequent `check` results (`src/cli/mod.rs:317`, `src/inspection/mod.rs:67`).

### Snapshot Capture, Comparison and Reassessment

1. `snapshot save` performs normal discovery/guarded analysis and passes the report plus capture start time to `Store::save`, preserving partial/blocked/aborted status (`src/cli/snapshots.rs:60`).
2. Storage combines the report with a local-instance/game/profile comparison key and timestamps. Canonical JSON is hashed into the snapshot ID; publication cannot replace a different immutable capture (`src/snapshots/store.rs:55`, `src/snapshots/mod.rs:22`).
3. `compare` validates both captures and requires identical comparison keys. It compares semantic projections, matching binary inventory by area/role/content hash rather than transient scan slot (`src/snapshots/compare.rs:20`, `src/snapshots/compare.rs:75`, `src/snapshots/compare.rs:158`).
4. `reassess` evaluates stored facts using embedded catalogs without collecting or writing. User experience marks are stored separately and do not approve rules (`src/snapshots/mod.rs:64`, `src/snapshots/store.rs:180`).

**State Management:**
- Working state is per invocation: discovered `Game` handles, `Configuration`, observations/gaps, and the final report (`src/collection/model.rs`, `src/collection/adapters.rs`, `src/collection/mod.rs`).
- Shared mutable runtime state is per guard, using `Arc<Mutex<Shared>>` and `Arc<AtomicBool>`; no application-wide mutable singleton is detected (`src/guard/mod.rs:113`).
- Registrations and integration policies live in tool-owned XDG config paths; snapshots use XDG data and marks use XDG state (`src/storage.rs:35`, `src/collection/policy.rs:21`, `src/snapshots/store.rs:29`).
- Application persistence is JSON, not a database. SQLite is used only to query a bounded, read-only in-memory copy of Lutris's library index (`src/collection/lutris_library.rs:81`, `src/collection/lutris_library.rs:106`).

## Key Abstractions

**`Fact<T>` and `LaunchProfile`:**
- Purpose: Carry normalized values with their origin and evidence kind, including unavailable values.
- Examples: `src/model.rs:198`, `src/model.rs:267`, `src/launch.rs:97`.
- Pattern: Preserve unknowns; never turn missing configuration or an included component into an effective-runtime claim.

**`Game` versus `GameSummary`:**
- Purpose: Separate private discovery handles from shareable game identity.
- Examples: `src/collection/model.rs:97`, `src/collection/discovery.rs:230`.
- Pattern: Keep installation paths and launcher-local identifiers on the non-serializable handle; export only the summary projection.

**`Host` / `Collector`:**
- Purpose: Restrict and substitute host access while recording observations and failures.
- Examples: `src/collection/io.rs:35`, `src/collection/adapters.rs:37`, `src/collection/tests.rs:31`.
- Pattern: Extend adapters through this existing capability, not direct filesystem or subprocess calls:

```rust
pub(crate) trait Host {
    fn read(&self, path: &Path, limit: u64) -> Result<Data, Issue>;
    fn list(&self, path: &Path) -> Result<Vec<Entry>, Issue>;
    fn resolve_root(&self, path: &Path) -> Result<PathBuf, Issue>;
}
```

**`Guard` and inspection `Packet`:**
- Purpose: Serialize admission against the process-monitor state and validate subprocess evidence.
- Examples: `src/guard/mod.rs:195`, `src/inspection/model.rs`, `src/inspection/worker.rs:174`.
- Pattern: Carry the same guard through configuration and file reads; accept only bounded, validated packets from the worker.

**Catalog rule / source / review / resolution:**
- Purpose: Distinguish source evidence, rule approval, applicability and final recommendation.
- Examples: `src/catalog.rs`, `src/model.rs:348`, `src/model.rs:390`, `src/rules/resolution.rs`.
- Pattern: Maintain source-pinned review metadata; conflicting or unresolved rules withhold advice instead of selecting a stronger-looking rule silently.

**Snapshot / capture / comparison key:**
- Purpose: Retain an immutable redacted assessment and compare compatible captures independently of current host state.
- Examples: `src/snapshots/model.rs`, `src/snapshots/mod.rs:31`, `src/snapshots/store.rs:75`.
- Pattern: Treat snapshot IDs as content addresses, preserve canonical encoding, and keep mutable experience marks separate.

## Entry Points

**User binaries:**
- Location: `src/main.rs`, `src/bin/gsadvisor.rs`; both declared in `Cargo.toml`.
- Triggers: `gamesetupadvisor` or `gsadvisor` invocation.
- Responsibilities: Call shared CLI code; no distinct business behavior belongs in either wrapper.

**Internal inspection worker:**
- Location: `src/cli/mod.rs:27`, `src/inspection/worker.rs:23`.
- Triggers: Parent self-execution with `--__inspection-worker-v1`, parent PID/start time and a read-only stdin descriptor.
- Responsibilities: Harden, inspect one file as data, return a bounded protocol packet and exit.

**Reusable library:**
- Location: `src/lib.rs`.
- Triggers: CLI calls, integration tests, the contract-generation example and the separate fuzz crate.
- Responsibilities: Expose collection, assessment, reports, inspection and history APIs without depending on Clap (`tests/core_contract.rs`, `examples/update_contracts.rs`, `fuzz/Cargo.toml`).

## Architectural Constraints

- **Threading:** Synchronous CLI/collection with a dedicated polling thread per guard and sequential per-file worker processes. Guard polls every 100 ms and treats a heartbeat older than 250 ms as stale; it is not a daemon or async task runtime (`src/guard/mod.rs:20`, `src/guard/mod.rs:176`, `src/collection/selection.rs:249`).
- **Global state:** Catalog text and version identifiers are immutable constants; guard state is instance-owned. Worker panic-hook suppression is process-global but confined to worker entry (`src/catalog.rs:10`, `src/lib.rs:17`, `src/guard/mod.rs:119`, `src/inspection/worker.rs:29`).
- **Circular imports:** Cargo package cycles are not detected. Sibling modules do have bidirectional type references: advice consumes `AutomaticReport`, which embeds advice context/results; core model and version types also reference one another. Do not assume a strictly one-way module graph (`src/advice/mod.rs:10`, `src/collection/model.rs:204`, `src/model.rs:222`, `src/versions.rs`).
- **Read/write separation:** Collection has no network/write/command capability. Tool-owned writes belong to registration, policy or history storage, not adapters (`src/collection/io.rs:1`, `src/storage.rs`, `src/collection/policy.rs`, `src/snapshots/store.rs`).
- **Linux/unprivileged execution:** Guard and worker rely on Linux `/proc`, Unix descriptors and `rustix`; unsafe application code is forbidden. No privilege escalation or runtime injection belongs in collection (`src/guard/procfs.rs`, `src/inspection/worker.rs`, `Cargo.toml:36`, `CONTRIBUTING.md`).
- **Bounded work:** Host reads enforce operation/time/byte budgets; manual inspection caps selections at 32, PE files at 1 GiB, and worker parsing uses a 64 MiB cache plus process limits. Extend coverage without bypassing these boundaries (`src/collection/io.rs:56`, `src/inspection/mod.rs:19`, `src/inspection/pe.rs`, `src/inspection/reader.rs`, `src/inspection/worker.rs:69`).
- **Conservative scope:** Included/configured evidence is not runtime verification; unsupported launch chains, dynamic loading, native inspection and real launcher-chain verification remain explicit gaps (`src/collection/mod.rs:176`, `src/collection/selection.rs:55`, `src/inspection/mod.rs:40`).
- **Stable contracts:** Schema fields and serialized enum names are compatibility surfaces. Snapshot decoding requires canonical snapshot-v1 data containing automatic-v2 reports; update contract fixtures intentionally, not from tests (`src/snapshots/store.rs:200`, `tests/collection_contract.rs`, `tests/history_contract.rs`, `CONTRIBUTING.md:28`).
- **Project guidance:** Use English, synthetic fixtures, pinned/licensed sources and review-gated rules. `CONTRIBUTING.md` supplies these constraints; no project-local skill directories are detected at `.claude/skills/` or `.agents/skills/`.

## Anti-Patterns

### Using the Output Envelope as the Evaluation Input

**What happens:** `advice::assess` consumes the entire `AutomaticReport`, while that report embeds `advice::Context` and `advice::Report`. Collection builds the envelope with `advice: None` and fills it afterward (`src/advice/mod.rs:420`, `src/collection/model.rs:204`, `src/collection/mod.rs:228`).

**Why it's wrong:** This couples evaluator inputs to output/schema evolution and makes independently testing or reusing advice require a full collection report, rather than just relevant facts (`src/advice/tests.rs`, `src/snapshots/mod.rs:98`).

**Do this instead:** Keep new evaluators pure and pass the minimum typed fact/context inputs, following `assess_settings(&LaunchProfile, &Catalog)` in `src/rules.rs:70`. Keep report assembly in `src/collection/mod.rs`; preserve serialization compatibility when reducing the existing coupling.

### Uncentralized String-Key Contracts Between Modules

**What happens:** Collectors populate string-keyed declaration maps, and assessment/presentation reconstruct keys such as `cs2.saved.{key}` independently (`src/collection/cs2.rs:40`, `src/collection/model.rs:192`, `src/advice/mod.rs:25`, `src/collection/presentation.rs:109`).

**Why it's wrong:** Key spelling and value interpretation become an implicit cross-module API; a rename can silently become missing evidence instead of a compiler error (`src/advice/mod.rs:25`, `src/collection/cs2_tests.rs`).

**Do this instead:** Prefer shared typed declarations or centralized keys when extending these contracts, using `EnvironmentKey`/`Fact<T>` in `src/model.rs` as the existing typed pattern. Test producer-to-consumer behavior in `src/collection/cs2_tests.rs` and `src/advice/tests.rs`, not only parsing in isolation.

## Error Handling

**Strategy:** Fail conservatively at trust boundaries, retain explicit partial evidence/coverage, and expose sanitized errors rather than private paths or raw commands (`src/collection/model.rs`, `src/inspection/model.rs`, `src/cli/mod.rs`).

**Patterns:**
- Library orchestration/storage APIs generally return `Result<_, &'static str>`; CLI maps these to static messages and numeric statuses. Parsing/usage errors use 2, operational/output failures use 1 (`src/cli/mod.rs:193`, `src/cli/mod.rs:466`, `src/storage.rs`).
- Recoverable collection failures become `Gap { area, source, issue }` and binary failures become `FileReport.issue`; missing optional configuration can remain absent without inventing an error or a default (`src/collection/adapters.rs:63`, `src/collection/model.rs:72`, `src/inspection/mod.rs:101`).
- Assessment statuses map to completed 0, partial 3, blocked 4, aborted 5 and failed 1; stored-evidence reassessment explicitly returns 3 (`src/cli/mod.rs:253`, `src/cli/snapshots.rs:154`).
- Guard interruption withholds setting recommendations and advice actions. Guard completion and overall evidence completeness are separate concepts (`src/rules.rs:80`, `src/advice/mod.rs:388`, `src/collection/mod.rs:170`).
- Worker failure/timeouts/protocol errors discard unusable evidence; cleanup kills and reaps the owned worker process group (`src/inspection/worker.rs:174`, `src/inspection/worker.rs:209`).

## Cross-Cutting Concerns

**Logging:** No structured logging/telemetry framework is detected. The CLI writes reports to stdout and static errors to stderr; guard transitions, observations and coverage carry diagnostic evidence in reports (`src/cli/mod.rs:57`, `src/cli/mod.rs:469`, `src/guard/mod.rs:50`, `src/collection/model.rs:77`).

**Validation:** Validate IDs, revisions, paths, supported parser subsets, catalog review/source consistency, file identity and snapshot hashes at their boundaries. JSON Schema contract tests protect the exported shapes (`src/model.rs:303`, `src/versions.rs`, `src/privacy.rs:13`, `src/collection/formats.rs`, `src/catalog.rs:73`, `src/snapshots/mod.rs:42`, `tests/report_contract.rs`, `tests/history_contract.rs`).

**Authentication:** Not applicable as a service concern: no login/API server exists. OS user identity, process visibility and private tool-owned filesystem access are the local boundaries (`src/guard/procfs.rs`, `src/storage.rs:149`, `src/snapshots/store.rs:210`).

**Privacy and provenance:** Serialize installation paths as `$GAME`, keep raw launcher/process identity out of report DTOs, and retain only allowlisted values. Pair reported facts with their origin, source labels, evidence kind and catalog hashes (`src/privacy.rs`, `src/collection/model.rs:97`, `src/guard/mod.rs:68`, `src/launch.rs:43`, `src/collection/adapters.rs:63`).

---

*Architecture analysis: 2026-11-01*
