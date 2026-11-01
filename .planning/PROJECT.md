# GameSetupAdvisor

## What This Is

GameSetupAdvisor is an existing Rust/Linux application that helps a user assess a selected game's setup through automatic, read-only collection and sourced, deterministic evaluation. This planning cycle expands its narrow assessment coverage into reusable, version-aware whole-setup decisions and adds a first-class desktop application alongside the existing CLI/text/JSON interfaces. The desktop experience must make substantial assessment data understandable and navigable, not reproduce the CLI as a dense text block.

## Core Value

Help users understand and choose a useful, sourced, deterministic, version-aware game setup by assessing all supported relevant settings and interactions before weighting and presenting the findings.

## Requirements

### Validated

Brownfield baseline inferred from the implemented-state maps dated 2026-11-01 and source-recorded verification, not independently rerun during this ingest. These are existing capabilities with documented limits, not a claim of completed whole-setup acceptance or approved recommendations.

- ✓ Both `gamesetupadvisor` and `gsadvisor` expose the same CLI, text/JSON reports, versioned schemas and status exits.
- ✓ Discovered-game selection leads to automatic collection through supported Steam, Faugus, Lutris and Heroic subsets, with native/Flatpak integration policies; manual registrations remain an optional, separate fallback.
- ✓ Selected-game configuration and bounded static PE inspection use the existing process guard and read-only collection boundary; native Linux/runtime scoping and explicit evidence gaps already exist.
- ✓ Typed evidence, conservative version interpretation, source metadata, draft gating and same-setting conflict resolution are implemented, with limited setting coverage.
- ✓ Immutable snapshots, semantic comparison, separate experience marks and stored-evidence reassessment already exist.
- ✓ Synthetic fixtures, schema/golden contracts, lifecycle checks and a shared local/CI validation gate are established. Their existence does not prove real launcher coverage, gameplay compatibility or performance gains.

### Active

- [ ] Deliver a usable Linux desktop workflow early: select a discovered game, assess it, understand the available overview and explore findings, evidence and gaps without mandatory manual entry.
- [ ] Account for the whole relevant setup, including supported settings, aliases, composite tokens, defaults, declarations, prerequisites and explicit extraction/evaluation gaps.
- [ ] Supply version-matched knowledge with declared lookup behavior, useful disconnected operation and safe refresh outcomes, without promoting fetched material into approved advice.
- [ ] Deliver reusable cross-game, cross-version checks and cross-layer interactions that produce useful, reviewed decisions across multiple setting categories.
- [ ] Explain priority and tradeoffs while retaining complete detailed results; presentation filtering must never reduce the assessment work performed.
- [ ] Extend existing immutable history to the expanded knowledge/assessment model and expose original captures, comparisons, experience marks and explicit reassessment in the desktop UI.

The 32 checkable requirements and their provenance are in `.planning/REQUIREMENTS.md`.

### Out of Scope

- An LLM-dependent core or AI-provider integration — the user selected a fully useful deterministic core; optional AI needs a separate future decision.
- Automatic game, launcher, runner, driver or system changes — the advisor explains manual actions and reversible trials, not an optimizer that applies them.
- Executing inspected libraries, launcher/adaptation scripts or fetched code; privileged inspection, hooking or injection — these violate the retained collection boundaries.
- Telemetry or uploading private configuration — permission for declared public knowledge lookups does not authorize either.
- A latency-only product, a short hardcoded per-game tips catalog, or an all-unknown inventory presented as completion — these do not meet the agreed product goal.
- A TUI or browser-only deliverable in place of the desktop application — the user explicitly selected desktop delivery. No additional host operating-system support is promised.
- Invented FPS/latency benefits, goals, numerical KPIs or deadlines — acceptance is useful sourced assessment, not unsupported measurements or targets.

## Context

### Approved planning inputs

- `.planning/intel/SYNTHESIS.md` synthesizes all 20 approved documents: 1 ADR-classified decision log, 12 SPECs, 0 PRDs and 7 DOCs. Source details remain in `intel/decisions.md`, `intel/constraints.md` and `intel/context.md`; `intel/requirements.md` correctly has no PRD-derived entries.
- Product requirements are derived from the agreed clarifications in `docs/decisions.md` and the intent/operational acceptance in `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md`, especially sections 1, 6 and 10. This is not a fabricated PRD.
- `.planning/intel/USER-CONTEXT.md` records the user's 2026-11-02 readability problem, explicit **Desktop application** selection and **Create planning setup** approval for these four files.
- `.planning/INGEST-CONFLICTS.md` records 0 blockers, 0 warnings and 0 informational conflicts. That does not approve proposed architecture or draft rules.
- No formal Accepted ADR exists in the ingest. Confirmed product choices below come from explicit user statements/clarifications, not an invented ADR lock.
- Root `PLAN.md` and `.planning/ingest-archive/` are not planning inputs. Historical source phases 0–4 describe prior work; this new GSD cycle starts at Phase 1 without reopening those completed slices.

### Implemented foundation and limitations

The codebase maps describe one library crate and two thin CLI binaries, Rust 2024/toolchain 1.99.1, synchronous collection, an isolated PE worker, embedded TOML knowledge and versioned JSON contracts. The useful seams are the library assessment APIs, `Host`/`Collector`, the selected-game guard, typed provenance and snapshot storage. There is no implemented desktop framework, remote-knowledge client/cache or whole-setup priority engine.

Settings catalog 0.2.1 has four draft rules; the separate advice catalog has four draft candidates. Three advice candidates matched documented local setups, but none is approved for publication. The Space Marine 2 v1 frame-generation recommendation and its useful-recommendation acceptance claim were withdrawn; v2 requires additional applicability evidence and has no active approval. Architectural approval, source research, synthetic reviews and user-experience marks cannot reinstate it.

Available CS2 and Space Marine 2 installations are real validation cases, not scope boundaries. Included files, saved configuration, exact artifact identity, launcher declarations and historically observed facts have different meanings; none alone proves effective runtime selection or performance benefit. Native ELF/script inspection, runtime GPU/component selection and real launcher early-start coverage remain gaps unless separately established.

Phase planning must consult `.planning/codebase/{ARCHITECTURE,STACK,STRUCTURE,TESTING,CONVENTIONS,CONCERNS}.md`. Relevant risks include manual-registration provenance validation and storage privacy/crash handling, stale integration locks, guard behavior during slow I/O, parallel assessment paths, string-keyed facts, resource budgets and snapshot serialization compatibility. These are targeted integration concerns, not a mandate for a separate refactoring phase. The maps are static analysis, not fresh test or exploit results.

### Operational acceptance

- Account for supported version-scoped settings, aliases and composite tokens; expose meaning, configuration/origin, defaults, prerequisites and exactly what remains unknown.
- Assess all supported relevant settings and interactions before weighting or filtering. Include useful no-change/default/inapplicability conclusions, not just proposed edits.
- Produce useful sourced real reports across multiple categories, including beyond latency and cleanup. Preserve review/applicability gates rather than manufacturing advice to satisfy acceptance.
- Exercise ordinary CLI and desktop workflows on available real installations. Separately use invented game identities, runner versions and failure scenarios to establish reuse, version boundaries and conservative behavior; synthetic checks are not gameplay validation.
- Make priority explainable and detailed assessments complete. Missing evidence, unsupported checks and resource-limited unfinished work must not disappear behind a concise summary.

## Constraints

- **Platform and architecture**: Retain the Rust/Linux core and existing CLI/text/JSON contracts. UI framework, process integration and packaging are open; the desktop must preserve the guard's host-visibility requirements rather than assume sandbox packaging is compatible.
- **Collection safety**: Keep unprivileged, bounded, read-only host access and the selected-game guard. Discovery's approved identity/index exception is not permission for unguarded configuration or bulk runner-content reads. No game-area writes or execution of inspected content.
- **Privacy and evidence**: Preserve private-path redaction and allowlisted export/storage contracts, including discarding unknown raw labels/values where required. Manual, included, configured and historical evidence must remain distinct; absence and uncertainty are not false/default/runtime facts.
- **Knowledge and review**: Apply sources to their supported families/releases/revisions. Preserve exact per-rule source/applicability review and conflict gates; new sources, changed revisions and draft previews cannot inherit approval silently.
- **Network permission**: Declared public lookups are permitted, not yet implemented. The decision-log correction supersedes the older product-wide network prohibition noted in the codebase maps; relevant implementation guidance must be reconciled before adding network code. Host collection does not acquire unrestricted network or command capabilities.
- **History and compatibility**: Existing snapshot bytes, IDs and recorded results remain immutable. Preserve omission semantics for compatible extensions and explicitly version incompatible contracts; unsupported formats must fail clearly.
- **Implementation conventions**: Use English, synthetic automated fixtures, typed domain contracts, intentionally reviewed schema/golden changes, the pinned Rust toolchain, forbidden application unsafe code and existing dependency/license gates. Maintain a collection-independent deterministic core shared by the UI and CLI.
- **Acceptance integrity**: Source approval, real-report usefulness, synthetic contract coverage and measured gameplay outcomes are separate evidence. No test count or successful guard completion substitutes for product acceptance.

## Key Decisions

| Decision | Rationale / provenance | Outcome |
|----------|------------------------|---------|
| Desktop application alongside the CLI | Explicit user choice and routing approval, `intel/USER-CONTEXT.md`, 2026-11-02; dense CLI output is hard to understand | Confirmed user choice; implementation pending |
| Broad assessment before weighting and selective presentation | Final scope corrections in `docs/decisions.md`; design §§1, 6, 10 | Confirmed direction; current engine is insufficient |
| Deterministic, version-aware, reusable core without an LLM | User clarification in decision log; design §§1–3 | Confirmed direction; broader checks pending |
| Automatic discovered-game assessment is the normal workflow | Automatic-workflow clarification and implemented collection contracts | Confirmed; retain manual fallback without making it mandatory |
| Declared network access is permitted; private uploads are not | Explicit correction in decision log | Confirmed permission, not an approved retrieval implementation |
| Retain draft/withdrawn rule status and immutable history | Current catalog, advice and withdrawal contracts | Existing behavior to preserve; no new recommendation approval |

### Open design choices for phase discussion

| Choice | Discussion phase | Status |
|--------|------------------|--------|
| Desktop toolkit, information architecture, core/worker integration, launch/install packaging and UI verification approach | Phase 1 | Pending; no toolkit or packaging technology selected |
| Supported initial provider/release/source formats and all-installed knowledge inventory guard contract; Valve Proton, GE-Proton and Proton-CachyOS are the proposed initial provider set | Phase 2 | Pending; preserve existing guard until a change is agreed |
| Automatic retrieval during `analyze` versus explicit refresh, no-network control/CLI spelling, endpoints, HTTP limits and cache policy | Phase 2 | Pending; proposed `--offline` behavior and 24-hour interval are not locked |
| Static definition packs, embedded bootstrap, cache/bundle serialization and publication/distribution | Phase 2 | Proposed, not approved; no endpoint or published reviewed bootstrap is assumed |
| Normalized definitions, expression vocabulary, shared resolver implementation and claim-level maintainer review workflow | Phase 3 | Proposed technical choices; existing per-rule review/conflict outcomes remain required |
| Deterministic priority policy and how to expose user-goal tradeoffs | Phase 4 | Pending; no invented gains, implicit user goal or numeric weighting formula |
| Knowledge retention, report/schema migration and bundle selection/network policy for expanded reassessment | Phase 5 | Pending; proposed bundle-based network-free reassessment is not a locked architecture; existing offline history remains available |

## Evolution

After each phase, move only verified outcomes into Validated, record decisions and changed scope, and update this description if reality changes. At cycle close, review the core value and exclusions; do not infer rule approval from roadmap completion.

---
*Last updated: 2026-11-02 after approved new-project ingest and desktop delivery selection*
