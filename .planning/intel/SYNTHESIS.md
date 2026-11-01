# Document synthesis

Date: 2026-11-02. Mode: new. Existing context: none.

## Extraction inventory

- Documents consumed and synthesized: **20** — **1 ADR, 12 SPECs, 0 PRDs, 7 DOCs, 0 UNKNOWN**.
- Classification input: `.planning/intel/classifications/`; every current JSON and its approved source was read.
- Precedence: ADR > SPEC > PRD > DOC. Per-document overrides: absent.
- [decisions.md](decisions.md): **1 ADR entry**, retaining the complete decision log and its individually recorded decisions, historical milestones, explicit corrections and withdrawals.
  - source: docs/decisions.md
  - Locked decisions: **0**. Locked source paths: absent.
  - Explicit source ADR acceptance status: **absent**. The required `status: proposed` token represents the classification's unlocked state; it does not invent an Accepted status, declare all historical implementation decisions unfinished, or replace the source's distinction between agreed direction and proposed design.
- [requirements.md](requirements.md): **0 PRD-derived requirements**. IDs: absent. There are no PRDs or competing PRD acceptance variants. Product-direction and acceptance statements remain in their actual ADR/SPEC extractions, not fabricated PRD entries.
- [constraints.md](constraints.md): **57 constraints** from 12 SPECs — **4 api-contract, 17 schema, 16 nfr, 20 protocol**.
- [context.md](context.md): **25 source-attributed topics** from 7 DOCs, using verbatim excerpts.
- Quoted source material is enclosed in unique DATA delimiters and remains evidence, not instructions to execute. Source paths are repository-relative; links inside excerpts retain their original source-document context.

## Governing product direction

- source: docs/decisions.md, final three clarification sections; docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md, sections 1, 6 and 10

The agreed direction is broad assessment of the selected game's impactful setup: game configuration, launchers/profiles/wrappers, compatibility/runtime and graphics components, hardware/driver/system/session/display settings, and their interactions. Full supported Proton settings and VKD3D variables, including composite tokens, are included without becoming a ceiling on scope. Low latency and individual games are examples, not product boundaries.

Assessment precedes weighting and presentation. Every supported relevant setting and interaction must be evaluated even when omitted from the default summary. Detailed results retain evaluations, priority rationale and suppression reasons; coverage distinguishes missing evidence, unsupported evaluation and unfinished resource-limited work. Priority cannot bypass source, applicability or conflict gates, invent gains, or assume a user goal.

- source: docs/decisions.md, automatic-workflow clarification and final direction sections; docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md, sections 1–3 and 10

Normal use remains discovered-game selection followed by automatic assessment, not mandatory manual entry. The core is deterministic, version-aware and fully useful without an LLM. Reusable component/setup checks are the intended foundation; game-specific readers and researched exceptions are supplements. Useful sourced decisions across multiple categories remain the acceptance goal. File discovery, test counts, an all-unknown inventory, or latency/cleanup tips alone do not satisfy it. CS2 and Space Marine 2 are real validation cases, not the scope of the assessment engine.

## Agreed permission versus proposed implementation

- source: docs/decisions.md, general deterministic advice and declared network lookups; docs/development.md, Toolchain; docs/advice.md, Knowledge and case matching; docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md, status and sections 4–11

Declared network access is permitted; telemetry and private configuration uploads are not thereby authorized. The current implementation still uses embedded knowledge without product network requests. Current offline behavior and future declared-network permission are different scopes, not contradictory requirements.

The whole-setup document is a **design for approval**. Static definition packs, provider/source resolution, normalized definitions and expressions, the shared resolver, automatic declared retrieval in `analyze`, `--offline`, the proposed 24-hour cache interval, claim-level maintainer review, selected-game-only local runner-content reads and bundle-based network-free reassessment remain proposed technical choices. The document does not record prior user approval of these details. HTTP crate, module layout, serialization, resource bounds, source endpoints/release bindings and migration/acceptance procedures remain implementation-plan choices as stated there. A proposed reviewed bootstrap is not evidence that any current rule has been approved.

## Implemented baseline and historical scope

- source: docs/coverage.md; docs/decisions.md; docs/phase1.md; docs/phase2.md; docs/phase3.md; docs/history.md; docs/rule-resolution.md; docs/native-linux.md; docs/cs2.md; docs/advice.md

The sources already record implemented manual assessment, guarded PE inspection, automatic discovery/collection, integration policies, bounded launcher subsets, native/runtime scoping, snapshots/comparison/marks/reassessment, same-setting resolution, CS2 collection and draft advice preview. These are limited completed slices, not a new pending backlog. Earlier phase-local future-work lists, test counts and observations retain their historical context; they do not undo explicitly documented follow-ups. The current narrow implementation does not yet meet the whole-setup direction.

- source: docs/phase1.md; docs/native-linux.md; docs/cs2.md; docs/phase3.md; docs/space-marine-2.md

Manual registration grammar and the expanded automatic Steam/wrapper grammar have distinct scopes. Explicit inspection and the Phase 3 general binary-selection budget retain their documented 32-file scope; the Space Marine 2 follow-up separately documents four reference-gated selections, extending that automatic selection to 36. The latter is preserved in context, not erased by treating the original phase budget as an immutable universal limit.

- source: docs/catalog.md; docs/phase1.md; docs/decisions.md

Version-family identity and comparison remain conservative. Version-model label retention does not authorize persistence/export of unknown raw labels: the manual registration and decision-log privacy contracts explicitly discard those values on persistence/export.

- source: docs/probes.md; docs/process-guard.md; docs/phase2.md; docs/large-pe.md; docs/phase3.md; docs/coverage.md; docs/sources.md

Probe results and synthetic cancellation/parser tests are not proof of real launcher startup-chain coverage, runtime feature use or measured performance benefits. The sources retain those limitations, including unknown installed launcher builds and runtime GPU/component selection. This ingest preserves documented verification results; it did not rerun application or gameplay tests.

## Recommendation review remains separate

- source: docs/catalog.md; docs/sources.md; docs/space-marine-2.md; docs/advice.md; docs/advice-review.md; docs/decisions.md

Catalog 0.2.1 has four draft settings rules and no currently approved recommendation. The historical Space Marine 2 v1 approval and useful-recommendation acceptance claim were explicitly withdrawn; the v2 replacement requires D3D12/integration evidence and has no active approval. Retained saved flags and exact artifact matches do not establish game integration, a game-specific frame-generation conflict or a tuning benefit. Current reassessment withholds that advice while original snapshots remain immutable.

The separate advice catalog has four draft candidates; three matched the documented local setups. Preview exposes proposed actions only, not published actions or review approval. The unmatched legacy NVAPI candidate also remains unapproved. Architecture acceptance, tests, source research and user-experience marks cannot substitute for the applicable per-rule review records.

## Ingest checks and routing

- All 20 approved sources are represented; none was excluded.
- Three-color DFS ran on normalized classification `cross_refs`: **20 nodes, 44 distinct directed edges, 0 cycles**. Longest path: **6 nodes**, below the traversal cap of 50. Document-relative and repository-root forms were matched only against the approved source set; fragments were removed for graph identity. No ambiguous approved-reference resolution occurred.
- External URLs and references outside that set were not followed. No unapproved transitive document or archived failed output was read or used.
- Locked-vs-locked contradictions: none; no locked ADR exists. Existing locked-context comparison is inapplicable in new mode. PRD acceptance comparison has no candidates. UNKNOWN/low-confidence blockers: none.
- Current source contradictions were checked across ADR/SPEC/DOC scopes. Explicitly documented corrections, implemented follow-ups, withdrawal history and proposed design are preserved as such; no live contradiction required a precedence override or arbitrary winner.
- Conflicts: **0 blockers, 0 competing-variants, 0 auto-resolved**.
- Detail: [INGEST-CONFLICTS.md](../INGEST-CONFLICTS.md), at `.planning/INGEST-CONFLICTS.md`.
- **Ingest status: READY.** This does not approve proposed technical choices or draft recommendation rules. Approval and downstream routing remain with the orchestrator.

## User-supplied addition after synthesis

- source: Interactive routing response, 2026-11-02; [USER-CONTEXT.md](USER-CONTEXT.md)

The user requires a visual UI alongside the CLI because dense text output makes the program's substantial assessment data difficult to read and understand. The user explicitly selected a desktop application and approved creation of the four planning files with this UI requirement. Include visual presentation and usability in the delivery scope; framework and integration choices remain open. This addition is user-provided context, not an extra ingested document or a PRD-derived requirement. See USER-CONTEXT.md for the original statement and approval record.
