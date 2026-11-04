# Roadmap: GameSetupAdvisor

## Overview

Extend the existing Rust/Linux advisor rather than rebuild its historical CLI, discovery, guarded collection or history slices. First deliver a usable desktop assessment workflow over available data. Then make version-matched whole-setup knowledge inspectable, turn it into reusable multi-category decisions, explain their priorities without hiding assessment work, and extend reproducible history into the desktop experience. The desktop and engine evolve together; a concise report is a presentation choice after assessment, not a shortlist of checks.

This is a new GSD cycle beginning at Phase 1. Historical source phases 0–4 are not these phases. Standard granularity and sequential IDs are used as defaults because no config exists; no configuration or implementation plans are created here. The roadmap covers **32 active requirements, each assigned exactly once**.

## Phases

**Phase Numbering:** Integer phases are planned work; decimal phases are reserved for later insertions between them.

- [ ] **Phase 1: Desktop Assessment Workspace** - Select a discovered game and understand existing assessment data in a real desktop application without losing CLI or safety contracts.
- [ ] **Phase 2: Version-Matched Whole-Setup Explorer** - Inspect version-scoped setting knowledge and honest coverage, with declared lookup and resilient local knowledge use.
- [ ] **Phase 3: Reusable Whole-Setup Decisions** - Obtain complete supported evaluation, cross-layer reasoning and useful source-reviewed decisions across categories and games.
- [ ] **Phase 4: Explainable Priorities and Complete Reports** - Understand what matters first while retaining every assessed result and its evidence, priority and suppression rationale.
- [ ] **Phase 5: Reproducible Desktop History** - Save, compare and explicitly reassess expanded reports while preserving original evidence and historical identity.

## Phase Details

### Phase 1: Desktop Assessment Workspace

**Goal**: Users can select a discovered game and understand its available assessment through a navigable desktop interface, with the existing CLI and collection protections intact.
**Depends on**: Nothing (first phase; builds on the implemented brownfield baseline)
**Requirements**: UI-01, UI-02, UI-03, CORE-01, SAFE-01, SAFE-02
**Success Criteria** (what must be TRUE):
  1. User can launch a desktop application, select a discovered installation and request automatic assessment without mandatory settings forms, a terminal workflow or an external-browser-only interface.
  2. User can identify the selected setup, navigate a structured overview to a finding's available evidence/coverage and back, using keyboard controls and resizing/scrolling without losing essential information; the UI does not render one undifferentiated CLI-text block.
  3. User can distinguish loading/empty states and partial, blocked, aborted or failed reports; a completed guard does not appear as complete coverage, and safely retained evidence remains distinguishable from missing evidence.
  4. For equivalent captured facts and knowledge, desktop and both CLI entry points expose the same conclusions, while documented text/JSON, status and versioned-contract behavior remains available.
  5. Desktop assessment neither changes game/launcher/runner/system settings nor executes inspected content; guarded/bounded collection, interruption withholding, private-data redaction and evidence-kind distinctions remain observable in results and boundary checks.
**Plans**: 4/10 plans complete; 01-05 halted at Task 2 local lifecycle/native gates (1/2 tasks complete)
**Wave 1**
- [x] 01-01-PLAN.md

**Wave 2** *(complete: actual host-Wayland tracer, separate X11 compatibility and five-area workspace)*
- [x] 01-02-PLAN.md

01-01 completed only the adoption-review prelude. UI-01, UI-02, UI-03, CORE-01, SAFE-01 and SAFE-02 remain pending until their implementation and verification are complete.

01-02-SUMMARY.md now has `status: complete` after the explicitly authorized bounded repair. Actual host-Wayland selection → Assess → guarded PE evidence passed before task 2 and again after extraction; X11 compatibility is separately verified. Prior halt/repair history is retained in the summary. This bounded slice does not complete the six whole-phase requirements or installed/human acceptance.

**Wave 3** *(complete: shared early worker dispatch and real collection progress)*
- [x] 01-03-PLAN.md

01-03-SUMMARY.md records both TDD tasks, accepted three-binary PE evidence, real observer/admission boundaries, nonblocking progress and frozen elapsed time. Host-Wayland default/strict tracers, separately labeled X11 compatibility and the full shared gate pass. Whole-phase requirements and native-human acceptance remain pending.

**Wave 4** *(complete: installation-keyed library, safe refresh and final native/shared verification)*
- [x] 01-04-PLAN.md

01-04-SUMMARY.md has `status: complete`: both RED/GREEN task pairs and scoped observer/driver repairs are committed. The full default shared gate passed after the observer repair. The orchestrator's user-authorized final 2026-11-04 host-Wayland default/strict batch passed 2/2 with actual Wayland, accepted PE and unchanged fixtures; separate X11 evidence remains separately labeled. Original failures and historical-attribution limits are preserved in the summary and resolved debug archives. WINDOWS 20 and 21 are fixed. This library/workspace slice does not complete any of the six phase-wide requirements or human appearance/keyboard/Orca/menu acceptance. That launch authorization is consumed; halted summaries must not count as completion.

**Wave 5** *(halted: Task 1 verified; Task 2 WIP needs local repair before fresh host-Wayland authorization)*
- [ ] 01-05-PLAN.md

01-05-SUMMARY.md has `status: halted`, **1/2 tasks complete**. Task 1's actual authorized host-Wayland default/strict tracer passed 2/2; `27419ec` records its GREEN transition against unchanged implementation `9720ae6`, preserving RED/history. Task 2 RED `a164bd1` and WIP `fd2b648` implement safe close and real lifecycle/guard checks; committed summary `ca5f1b2` preserves exact results. Full shared gate, 23 driver contracts and isolated X11 guard 7/7 pass; latest X11 lifecycle passes 5/6, with discovery dismissal failing native traversal. Repair budget is exhausted: use a fresh owner-scoped local repair before requesting the pending host-Wayland lifecycle 6 + guard 7 scenario/window batch. No Task 2 host windows were opened; prior authorization is consumed. Keyboard/default/Escape/focus/overflow and quit-error backstop remain human_needed. WINDOWS 22 fixed; 23 and 27–32 open. SDK filename-based counts must not count the halted summary: exactly **4/10 plans complete**, all six phase-wide requirements pending, no 01-06.

**Wave 6** *(blocked on Wave 5 completion)*
- [ ] 01-06-PLAN.md

**Wave 7** *(blocked on Wave 6 completion)*
- [ ] 01-07-PLAN.md
- [ ] 01-08-PLAN.md

**Wave 8** *(blocked on Wave 7 completion)*
- [ ] 01-09-PLAN.md

**Wave 9** *(blocked on Wave 8 completion)*
- [ ] 01-10-PLAN.md
**UI hint**: yes

**Scope notes**: Reuse existing discovery, collection and report capabilities. Current draft-only results are valid input for this initial slice, not evidence of useful-advice acceptance. Whole-setup categories not yet covered must remain visible as limits rather than be implied complete. Integrating the desktop must account for worker self-execution, host visibility and the mapped provenance/storage concerns.

**Discussion gate**: Select the desktop toolkit, information architecture, core/worker integration, launch/install approach and UI verification method. Packaging must not silently weaken the Linux guard. No framework, IPC technology or package format is preselected.

### Phase 2: Version-Matched Whole-Setup Explorer

**Goal**: Users can inspect what is known about their installed setup's supported settings and versions, what remains uncovered, and which public knowledge was used, even when retrieval is unavailable.
**Depends on**: Phase 1
**Requirements**: KNOW-01, KNOW-02, KNOW-03, COV-01, COV-02, NET-01, NET-02, NET-03, UI-04
**Success Criteria** (what must be TRUE):
  1. User can distinguish selected/recognized installed runner and component declarations from resolved upstream releases/revisions and exact artifact identity; floating/custom/unsupported identities remain explicit instead of receiving unrelated current-version semantics.
  2. User can find supported settings by component, name, alias or composite token and inspect their purpose, domain, default, configured origin, precedence, availability and prerequisites—or the specific missing information. The version-scoped inventory accounts for supported source controls beyond the old local-value allowlist.
  3. User can inspect coverage across game, launcher/profile/wrapper/tool, runtime/component, hardware/driver/system/session and display categories, distinguishing discovery, collection/default resolution, evaluation, inapplicability, missing evidence, unsupported assessment and resource-limited work. Unrecognized source constructs and unfinished work do not disappear.
  4. User sees the purpose, domains and public identifiers before knowledge requests, with no private uploads or broken JSON output; choosing no-network operation or encountering a fetch failure retains collected facts and independently supported results with localized knowledge gaps.
  5. User can refresh knowledge and inspect revision/freshness information; failed or rejected refreshes preserve the prior usable knowledge, and newer material is not silently treated as applicable or reviewed.
**Plans**: TBD
**UI hint**: yes

**Scope notes**: The coverage matrix includes the full supported Proton/VKD3D settings and token surfaces plus related DXVK/NVAPI, game, tool, driver, system and display domains. It is not a new Proton-only ceiling. This phase delivers an inspectable knowledge capability; inventory alone is not final product acceptance. Initial provider/release/source-format boundaries must be explicit, with the goal of all installed-version context and honest unknowns.

**Discussion gate**: Confirm source providers/endpoints/release bindings, the proposed initial Valve/GE/CachyOS formats, and the all-installed inventory's local-read guard contract. Automatic retrieval in `analyze`, the `--offline` interface, a 24-hour refresh interval, static packs, a reviewed bootstrap, storage/HTTP implementation and resource bounds remain proposals. Existing permission for identity/index reads does not authorize a bulk runner-content scan. A source endpoint or approved bootstrap must not be assumed to exist.

### Phase 3: Reusable Whole-Setup Decisions

**Goal**: Users receive useful, source-reviewed setup decisions across multiple categories from complete supported evaluation and reusable cross-layer checks, not a growing list of hardcoded game tips.
**Depends on**: Phase 2
**Requirements**: EVAL-01, EVAL-02, EVAL-03, EVAL-04, RULE-01, RULE-02, ADVICE-01, ADVICE-02, UI-05
**Success Criteria** (what must be TRUE):
  1. User receives evaluations for all supported relevant settings, including unset/default, no-change, overridden and inapplicable cases, with defaults/precedence, obsolete/ignored controls, invalid values and prerequisites explained. Equivalent scoped facts for another game yield the same general conclusions without a new per-game evaluator.
  2. User can inspect cross-layer interactions and their affected settings across the whole-setup matrix; missing API, integration, device or other prerequisite evidence blocks only dependent conclusions and is never replaced by an assumed runtime fact.
  3. Draft, withdrawn, stale-review, insufficient-evidence and conflicting proposals cannot become published actions. Aliases and different assessment paths cannot evade conflict withholding; source/review reasons remain inspectable, and evidence rank does not choose a winner.
  4. User can open a supported decision in the desktop and CLI to understand its applicable versions, sources, conditions and any manual change/trial, including location, relevant preserved settings, tradeoffs and undo. User goals and measured gains are not invented.
  5. Ordinary automatic desktop and CLI reports on available real installations provide useful sourced decisions across multiple setting categories, beyond latency and cleanup, with actual applicable reviews. An all-unknown inventory or draft-preview-only demonstration does not pass; CS2 and Space Marine 2 are validation cases, not engine boundaries.
**Plans**: TBD
**UI hint**: yes

**Scope notes**: Extend normalized evidence and collection where supported decisions require it; retain existing collectors and conservative unknowns. General checks own reusable semantics, while researched game readers/exceptions remain scoped supplements. No existing draft or withdrawn rule is automatically selected for promotion. Real-report usefulness and synthetic demonstrations of independent game/version reuse must be recorded separately.

**Discussion gate**: Confirm normalized definitions, expression representation, cross-path consistency/resolver design, per-claim publication workflow, initial useful category coverage and real-report acceptance procedure. A shared resolver and claim-level maintainer-review design are proposed implementations, not prior user approvals. Actual source/applicability reviews are a delivery gate, not something the roadmapper supplies.

### Phase 4: Explainable Priorities and Complete Reports

**Goal**: Users can understand which findings matter most and why, while freely exploring the entire completed assessment without hiding gaps or weakening evidence gates.
**Depends on**: Phase 3
**Requirements**: PRIO-01, PRIO-02, UI-06
**Success Criteria** (what must be TRUE):
  1. User can explain a finding's deterministic priority through applicability, documented impact, evidence, interaction/conflict severity, goal tradeoffs and change cost. Material compatibility/stability concerns, sourced trials and informational cleanup are distinguishable, with relevant quality/resource/power dimensions and unknown impact preserved.
  2. User can search, filter, group or limit the desktop summary, then reveal omitted findings and their suppression reasons; the assessed setting/interaction set and coverage ledger remain unchanged, and no priority setting turns withheld advice into an action.
  3. On a real multi-category report, user can move from the highest-priority findings to their evidence and uncertainty, then inspect evaluated no-change and suppressed results without resorting to a raw text/JSON dump. Detailed desktop/text/JSON output retains evaluations and priority rationale.
**Plans**: TBD
**UI hint**: yes

**Scope notes**: This is an engine-and-UI delivery boundary, not cosmetic polish. Ranking follows complete supported evaluation; it is not a scheduling shortcut that skips low-ranked checks. The broad coverage matrix must remain visible even when the summary is small.

**Discussion gate**: Specify the deterministic priority policy, explanations, summary selection and goal-dependent interaction design. Do not invent percentage gains, a default FPS/latency preference, confidence percentages or an arbitrary numerical success target.

### Phase 5: Reproducible Desktop History

**Goal**: Users can understand how setup evidence, knowledge and decisions differ over time through desktop history, without rewriting original captures or confusing reassessment with fresh observation.
**Depends on**: Phase 4
**Requirements**: HIST-01, HIST-02, HIST-03, HIST-04, UI-07
**Success Criteria** (what must be TRUE):
  1. User can explicitly save an expanded assessment, browse/reopen it in the desktop and identify its original collection status, facts, knowledge, sources/reviews and retained detailed findings, including priorities and summary-suppression reasons.
  2. User can compare compatible captures by configuration/evidence, coverage, knowledge and assessment changes, without implied causality or runtime change; separate experience marks neither mutate snapshots nor approve recommendations.
  3. User can explicitly reassess stored facts with available local knowledge without network requests or new host collection, including while the game runs, and distinguish the derived result from its original. The same identified facts and knowledge produce the same decisions rather than depending on live freshness metadata.
  4. Existing supported snapshots retain their original results, bytes and IDs; absent newer context is not invented, incompatible/unsupported schemas fail explicitly, and current reassessment continues to withhold the withdrawn recommendation while historical display preserves recorded results.
**Plans**: TBD
**UI hint**: yes

**Scope notes**: Reuse and extend the implemented snapshot/compare/mark/reassess machinery; do not rebuild historical Phase 4 as new pending work. History-only operations preserve the existing no-game-read boundary and the distinction between capture time, knowledge changes and today's unknown setup.

**Discussion gate**: Confirm expanded schema/compatibility handling, knowledge retention and selected-knowledge identity. The proposed bundle architecture, default bundle-selection/network policy and storage split remain unapproved details; the existing local/offline history capability is retained regardless of those choices.

## Cross-Phase Delivery Rules

- Keep the Rust/Linux core, both CLI names, bounded guarded collection, manual changes, privacy and immutable history throughout all phases. Requirement ownership is assigned once; these invariants do not expire after Phase 1.
- UI and CLI must consume consistent assessment semantics; no duplicate frontend rule engine or presentation-driven omission of checks. Specific integration technology is a Phase 1 decision.
- Full supported coverage and honest unsupported/missing/resource-limited states are required together. The declared coverage surface cannot shrink to the initial examples or the controls displayed in a summary.
- Extend established synthetic, schema/golden, privacy and lifecycle verification where relevant. Real launcher-chain coverage, real report usefulness, actual rule review and measured gameplay outcomes remain separate claims; unavailable cases must be disclosed rather than reported as passed.
- No implementation phase is executed by this roadmap. Proposed architecture requires the relevant discussion; the orchestrator owns review, verification and commits.

## Progress

**Execution Order:** 1 → 2 → 3 → 4 → 5

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Desktop Assessment Workspace | 4/10 | In Progress | - |
| 2. Version-Matched Whole-Setup Explorer | 0/TBD | Not started | - |
| 3. Reusable Whole-Setup Decisions | 0/TBD | Not started | - |
| 4. Explainable Priorities and Complete Reports | 0/TBD | Not started | - |
| 5. Reproducible Desktop History | 0/TBD | Not started | - |

**Coverage:** 32/32 active requirements mapped; 0 orphans; 0 duplicate assignments. Detailed traceability is in `.planning/REQUIREMENTS.md`.
