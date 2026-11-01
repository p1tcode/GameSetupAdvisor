# Requirements: GameSetupAdvisor

**Defined:** 2026-11-02
**Core Value:** Help users understand and choose a useful, sourced, deterministic, version-aware game setup by assessing all supported relevant settings and interactions before weighting and presenting the findings.

## Scope and Provenance

Here, **v1** means the active delivery scope of this new GSD planning cycle, not the first release of the existing application. Historical source phases 0–4 are baseline context, not newly pending implementation. A Pending requirement may extend or preserve an existing capability through the new desktop/whole-setup workflow.

All 20 approved documents were synthesized; there were **0 PRDs**. These requirements are derived from agreed product direction and operational acceptance preserved in ADR/SPEC intel, plus the user's desktop decision. Source keys below identify the actual evidence, not invented PRD entries or Accepted ADRs.

| Key | Approved source and preserved evidence |
|-----|---------------------------------------|
| U | `.planning/intel/USER-CONTEXT.md`: visual readability/navigation problem, desktop choice and planning-creation approval |
| D | `docs/decisions.md`, preserved in `intel/decisions.md`: automatic workflow, general deterministic advice/network permission and final whole-setup scope corrections |
| S | `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md`, preserved in `intel/constraints.md`: agreed intent (§1), architecture direction (§§2–3), proposed knowledge/evaluation details (§§4–9), operational acceptance (§10) and unresolved choices (§11) |
| W | `docs/phase3.md` and `docs/usage.md`: implemented discovery, guarded automatic workflow, interfaces and explicit coverage limits |
| B | `docs/phase1.md`, `docs/phase2.md`, `docs/process-guard.md`, `docs/large-pe.md`: evidence, privacy, manual-input, process/file admission and bounded-inspection contracts |
| C | `docs/catalog.md` and `docs/coverage.md`: conservative version identity, current draft catalogs and limited implemented coverage |
| R | `docs/rule-resolution.md` and `docs/advice.md`: source/review gates, same-setting conflict handling, draft preview and manual action semantics |
| H | `docs/history.md` and `docs/native-linux.md`: immutable snapshots, comparisons, separate marks, stored-evidence reassessment and compatible extensions |
| P | `docs/sources.md`, `docs/advice-review.md` and `docs/space-marine-2.md`: research versus approval, draft report review and withdrawn recommendation |

The design is **for approval**. Requirements state user-visible outcomes, not approval of static packs, a provider registry, a shared resolver, particular expression syntax, automatic network timing, `--offline`, a 24-hour cache or bundle-based reassessment. Those choices remain phase-discussion items in PROJECT.md. UI usability criteria operationalize U's readability/navigation goal; they do not imply that the user selected a toolkit or exact screen design.

## v1 Requirements

### Desktop Interface

- [ ] **UI-01**: User can launch a desktop application on the existing Linux target, select a discovered game and start automatic assessment without entering settings manually or using a terminal/external browser as the primary interface. *(U; D: automatic workflow; W)*
- [ ] **UI-02**: User can read a structured setup overview, move from a finding to its available evidence/coverage and back, and operate that path with keyboard navigation and ordinary window resizing/scrolling without losing essential labels or controls; the report is not one dense CLI-text block. *(U; S §§1, 6, 10)*
- [ ] **UI-03**: User can distinguish loading, empty discovery, partial, blocked, aborted and failed outcomes; guard completion is separate from assessment completeness, and unavailable evidence is not presented as an all-clear result. *(U; W; B)*
- [ ] **UI-04**: User can browse the version-matched setting inventory by setup category/component and find a setting through its name, alias or composite token, then inspect its semantics, provenance and gaps without reading raw JSON. *(U; S §§4–6, 10)*
- [ ] **UI-05**: User can open a decision's detail to inspect applicability, source/review/version evidence, blockers or conflicting findings and any permitted manual action/undo; draft preview, withheld advice and published guidance are visibly distinct. *(U; R; P; S §§6, 10)*
- [ ] **UI-06**: User can navigate an explainably prioritized summary, search/filter/group the completed results and reveal findings omitted from the summary together with their suppression reasons, without losing access to the full assessment or coverage ledger. *(U; D: final scope correction; S §§6, 10)*
- [ ] **UI-07**: User can explicitly save, browse and reopen assessments, compare compatible captures, manage separate experience marks and inspect original versus reassessed results through desktop history navigation. *(U; H; S §§9–10)*

### Interface Compatibility and Safety

- [ ] **CORE-01**: User can continue using both existing CLI names and their text/JSON workflows; for the same captured facts and knowledge, desktop and CLI expose consistent assessment conclusions and preserve documented status/schema semantics or explicitly version an incompatible change. *(D; W; B; S §§3, 9)*
- [ ] **SAFE-01**: Using the desktop or expanded collectors preserves unprivileged, bounded, read-only collection and selected-game guard admission: inspected content is never executed, game/launcher/runner/system settings are never changed, interrupted captures publish no actions and unverified launcher detection remains disclosed. *(B; W; S §3; P)*
- [ ] **SAFE-02**: Desktop reports, shareable text/JSON and snapshot payloads retain redaction of private paths, account identifiers, raw launch commands and disallowed raw values; manual assertions, included/configured/historical evidence and unknown runtime use remain distinguishable. *(B; W; H; S §3)*

### Version-Matched Setting Knowledge

- [ ] **KNOW-01**: User can see the selected and recognized installed runner/component families, release/channel declarations, supported source revision bindings and identity methods; unresolved custom/floating identities remain explicit, with no cross-fork ordering or substitution of current documentation for an older release. *(D: general deterministic advice; C; S §§5, 10)*
- [ ] **KNOW-02**: For each supported release/source format, user can account for every documented setting and recognized source control, including aliases and individual composite tokens; public tuning, compatibility, diagnostic, path and internal controls are distinguished, and extraction/semantic gaps are visible rather than hidden behind the current collection allowlist. *(D: scope corrections; S §§4, 6, 10)*
- [ ] **KNOW-03**: Each inventoried setting exposes its established meaning, domain/units, conditional default, configured value/origin, precedence, availability and prerequisites, or identifies exactly which information is missing; unset relevant settings are not omitted. *(S §§6, 10)*

### Whole-Setup Coverage

- [ ] **COV-01**: User can inspect a coverage matrix spanning game configuration, launcher/profile/wrapper/tool behavior, Proton/Wine/runtime, DXVK/VKD3D/NVAPI and related graphics components, hardware/driver/system/session/display settings and interactions; unimplemented categories remain visible and neither latency nor Proton/VKD3D alone defines the scope. *(D: final scope corrections; S §§1, 6, 10)*
- [ ] **COV-02**: User can distinguish discovered, collected/default-resolved, evaluated, known-inapplicable, missing-evidence, unsupported-assessment and resource-limited work, with source/collection/interpretation/evaluation gaps identifiable; hidden-from-summary is never a coverage state or proof a check ran. *(D: final scope correction; S §§6, 10)*

### Declared Knowledge Access

- [ ] **NET-01**: Before a public knowledge lookup, user can understand the requested provider domains, purpose and public identifiers; no private configuration or telemetry is uploaded, and notices preserve machine-readable CLI output and readable desktop status. *(D: network permission; S §§8, 10; U)*
- [ ] **NET-02**: User can obtain the assessment supported by available local knowledge without network requests; offline/unavailable knowledge affects only dependent conclusions and does not discard collected facts or unrelated valid findings. *(S §§8, 10; H)*
- [ ] **NET-03**: User can refresh version-matched knowledge and inspect its source revision/freshness; a failed, incomplete or rejected refresh leaves the prior usable knowledge intact, and recency alone never upgrades applicability or review approval. *(S §§4, 8, 10; R)*

### Reusable Whole-Setup Evaluation

- [ ] **EVAL-01**: User receives an assessment of every supported relevant setting and applicable interaction before presentation filtering, including unset/default, no-change, overridden and known-inapplicable results; finite limits leave explicit unfinished work instead of a false completed assessment. *(D: final scope correction; S §§6, 10)*
- [ ] **EVAL-02**: User receives sourced checks for defaults/override precedence, obsolete or ignored controls, invalid values and unmet prerequisites from normalized supported game, launcher/tool, runtime/component, hardware/driver/system and display facts, with unavailable evidence localized to the affected conclusions. *(S §§3, 6, 10)*
- [ ] **EVAL-03**: Equivalent relevant facts produce the same general assessment for different games within the applicable version scope; game-specific readers, compatibility exceptions and experience records supplement rather than replace reusable checks, and a title match alone does not establish applicability. *(D: general deterministic advice; S §§2–3, 5–7, 10)*
- [ ] **EVAL-04**: User can identify assessed cross-layer interactions, affected settings and required evidence, including conflicts and goal-dependent tradeoffs that isolated checks miss, without treating declarations or included components as proof of runtime integration. *(D: whole-setup corrections; S §§6, 10; P)*

### Trustworthy Decisions and Manual Guidance

- [ ] **RULE-01**: Every published actionable finding has applicable source/revision and human-review evidence; draft, withdrawn, stale-review or insufficiently established claims remain withheld, and new knowledge or architecture acceptance cannot approve them automatically. *(B; C; R; P; S §§4, 10)*
- [ ] **RULE-02**: Conflicting concrete proposals for the same setting, including aliases and proposals from different assessment paths/supplements, withhold a final choice; unresolved applicable reviewed constraints remain effective, evidence rank cannot select a winner and drafts/known-inapplicable rules do not veto valid advice. *(R; S §§6, 10)*
- [ ] **ADVICE-01**: User receives justified keep/change/remove guidance or a conditional manual trial only when supported, with the change location, conditions, tradeoffs, evidence limits, settings to preserve and undo step where relevant; the advisor neither invents the user's goal nor claims unmeasured gains. *(R; D: comparable experience; S §§6, 10)*
- [ ] **ADVICE-02**: Ordinary automatic reports on available real installations provide useful sourced decisions across multiple setting categories, including beyond latency and cleanup; justified defaults/no-change/inapplicability can be useful, but an all-unknown inventory or draft-only preview cannot satisfy delivery acceptance. *(D: final clarifications and withdrawal; S §10; P)*

### Explainable Priority and Complete Reports

- [ ] **PRIO-01**: User can understand deterministic finding priority through separate applicability, documented impact, evidence strength, interaction/conflict severity, goal tradeoffs and change-cost dimensions; compatibility, stability, performance/frame pacing, latency, visual quality, resource use and power are considered where relevant, while unknown impact is not treated as zero. *(D: weighting clarification; S §§6, 10)*
- [ ] **PRIO-02**: Detailed desktop/text/JSON results retain all completed evaluations, priority rationale and summary-suppression reasons; changing grouping, filters or the summary limit changes presentation only and never weakens source/applicability/conflict gates or the assessed setting/interaction set. *(D: final scope correction; S §§6, 10; U)*

### Reproducible History

- [ ] **HIST-01**: Expanded reports and saved assessments identify their captured facts, selected knowledge identity, definition/check versions, source revisions, review and collection status, and retain detailed evaluations/priority/suppression; identical captured facts and identified knowledge yield identical decisions independent of live freshness metadata. *(H; S §§6, 9–10)*
- [ ] **HIST-02**: User can reopen existing supported snapshots with their original results, bytes and IDs unchanged; absent new context remains absent/unknown, and unsupported or incompatible schemas are handled explicitly rather than silently reinterpreted or rewritten. *(H; S §§9–10)*
- [ ] **HIST-03**: User can explicitly reassess captured facts using available local knowledge without network requests or fresh game/launcher/runner collection, including while the game runs, and receive a separate derived result that identifies its capture/knowledge and preserves the original. *(H; S §§9–10; U)*
- [ ] **HIST-04**: User can distinguish captured configuration/evidence, coverage, knowledge and assessment differences when comparing compatible expanded snapshots; differences do not imply causality or runtime change, and experience marks remain separate from immutable evidence and recommendation approval. *(H; R; S §9)*

## Delivery Acceptance and Interpretation

- The coverage matrix includes renderer/API/device/feature selection; game graphics, resolution, upscaling and feature combinations; launcher inheritance/wrappers/overrides; synchronization/scheduling; memory/allocation/upload/queues; shader/pipeline caching; presentation/frame caps/VSync/latency; DLL/component/NVAPI compatibility; Wayland/HDR/display integration; driver/hardware/CPU/power/session state; and correctly classified diagnostic/path controls. These are coverage dimensions, not a promise to infer unavailable runtime facts.
- The goal is all installed-version context with explicit supported source/release formats. Phase 2 must settle those formats and the inventory guard contract; the proposed initial provider families are Valve Proton, GE-Proton and Proton-CachyOS with referenced components. Unknown forks/builds/formats remain visible gaps, not silently supported versions.
- Real acceptance uses the normal CLI and desktop on available installations, including CS2 and Space Marine 2. They are validation cases, not evaluator scope limits. Useful multi-category decisions require actual applicable source review; existing draft candidates are not preselected winners.
- Synthetic independent game identities and runner versions separately demonstrate reuse and version boundaries. Negative cases cover changed formats, unknown custom builds, alias/override precedence, conflicts, resource limits, interruption, network/offline failures, refresh preservation and old snapshots. Synthetic reviews, guard timings and test counts establish neither production approval nor gameplay benefits.
- No-network assessment and existing offline history are capabilities to preserve. The precise `--offline` interface, automatic lookup timing, refresh interval, static pack/storage mechanism, maintainer review process, resolver design and expanded bundle-selection/reassessment policy remain unapproved implementation choices.

## v2 Requirements

No additional requirements are committed for v2. Optional AI-assisted functionality is a separately decided future possibility, not an approved feature or a dependency of this cycle. Unfinished whole-setup work must remain visible in coverage, not be silently deferred as v2 to claim completion.

## Out of Scope

| Feature | Reason |
|---------|--------|
| LLM core / AI-provider integration | User selected a deterministic, independently useful core |
| Automatic setting changes or execution of inspected/fetched code | Preserve read-only, unprivileged assessment and manual-action boundaries |
| Telemetry/private configuration uploads | Declared public lookups do not authorize private-data transfer |
| TUI/browser-only substitute for desktop | Contradicts explicit desktop delivery choice |
| Arbitrary fork/source/script interpretation or universal runtime verification | Supported formats and evidence limits must remain explicit |
| Automatic promotion of draft/withdrawn recommendations | Architecture, tests and fetched sources are not per-rule approval |
| Latency-only tips, hardcoded-game core or invented performance gains | Contradicts whole-setup scope and evidence-based acceptance |
| Additional host OS support or new numerical performance/business targets | Not requested or established by approved inputs |

## Traceability

Each active requirement has exactly one delivery owner. Safety and compatibility requirements remain invariants in subsequent phases without being assigned again.

| Requirement | Phase | Status |
|-------------|-------|--------|
| UI-01 | Phase 1 | Pending |
| UI-02 | Phase 1 | Pending |
| UI-03 | Phase 1 | Pending |
| UI-04 | Phase 2 | Pending |
| UI-05 | Phase 3 | Pending |
| UI-06 | Phase 4 | Pending |
| UI-07 | Phase 5 | Pending |
| CORE-01 | Phase 1 | Pending |
| SAFE-01 | Phase 1 | Pending |
| SAFE-02 | Phase 1 | Pending |
| KNOW-01 | Phase 2 | Pending |
| KNOW-02 | Phase 2 | Pending |
| KNOW-03 | Phase 2 | Pending |
| COV-01 | Phase 2 | Pending |
| COV-02 | Phase 2 | Pending |
| NET-01 | Phase 2 | Pending |
| NET-02 | Phase 2 | Pending |
| NET-03 | Phase 2 | Pending |
| EVAL-01 | Phase 3 | Pending |
| EVAL-02 | Phase 3 | Pending |
| EVAL-03 | Phase 3 | Pending |
| EVAL-04 | Phase 3 | Pending |
| RULE-01 | Phase 3 | Pending |
| RULE-02 | Phase 3 | Pending |
| ADVICE-01 | Phase 3 | Pending |
| ADVICE-02 | Phase 3 | Pending |
| PRIO-01 | Phase 4 | Pending |
| PRIO-02 | Phase 4 | Pending |
| HIST-01 | Phase 5 | Pending |
| HIST-02 | Phase 5 | Pending |
| HIST-03 | Phase 5 | Pending |
| HIST-04 | Phase 5 | Pending |

**Coverage:**
- v1 requirements: 32 total
- Mapped to phases: 32
- Unmapped: 0
- Duplicate phase assignments: 0

---
*Requirements defined: 2026-11-02*
*Last updated: 2026-11-02 after approved ingest, desktop requirement derivation and roadmap traceability*
