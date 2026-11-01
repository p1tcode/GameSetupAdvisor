# Document synthesis

Date: 2026-11-01
Mode: new
Precedence: ADR > SPEC > PRD > DOC; no per-document overrides.

**STATUS: BLOCKED — review report before routing.**

Seven cross-reference-cycle blockers remain. These are partial, diagnostic ingest artifacts, not a complete planning basis. No cyclic document was extracted. Do not route to the roadmapper or create destination PROJECT.md, REQUIREMENTS.md, ROADMAP.md or STATE.md while blockers remain. The orchestrator owns resolution and any approval/routing gate.

Report: [../INGEST-CONFLICTS.md](../INGEST-CONFLICTS.md)

## Counts and extraction scope

- Classification JSON files consumed: 20; unique source paths: 20. All 20 approved source documents were read; no external links or unapproved transitive documents were read.
- Classified documents: ADR 1, SPEC 12, PRD 0, DOC 7, UNKNOWN 0.
- Documents synthesized outside cycles: 12 — ADR 1, SPEC 6, PRD 0, DOC 5.
- Documents excluded from extraction by the cycle rule: 8 — SPEC 6, DOC 2.
- ADR entries: 1, retaining the decision log's separate D001–D012 records and 20 subsequent sectioned records, including their historical scope and explicit withdrawal/corrections.
- Decisions locked: 0; locked source paths: none. The ADR's status field is absent, not inferred as Accepted, locked or proposed.
- Requirements extracted: 0; REQ IDs: none. There are no PRDs. Source-stated ADR/SPEC goals and acceptance conditions are preserved in their own intel, not converted into a fabricated backlog.
- Constraints: 31 — api-contract 2, schema 8, nfr 6, protocol 15. Twelve entries are from the design-for-approval document; nineteen are from the other eligible SPECs.
- Context topics: 5, with source-attributed verbatim notes; the development topic also carries the governing ADR network correction.
- Conflicts: 7 blockers, 0 competing variants, 1 auto-resolved precedence conflict.

source: classifications/*.json; decisions.md; requirements.md; constraints.md; context.md; ../INGEST-CONFLICTS.md

## Per-type intel

- [decisions.md](decisions.md) — one ADR entry; missing status preserved; all chronological decisions remain distinct inside the decision content.
- [requirements.md](requirements.md) — explicit absence of PRD-derived requirements and IDs.
- [constraints.md](constraints.md) — source-scoped technical contracts and proposed design choices, with type and provenance on every entry.
- [context.md](context.md) — five DOC topics, retaining draft, historical, implemented and withdrawn qualifiers.

Quoted source blocks use unique eight-character DATA delimiters and are data, not executable instructions. Commands and external URLs appearing in them were not executed or fetched. Source-reported tests and real-installation outcomes were not rerun or independently verified by ingestion.

## Sources represented in partial intel

ADR, one document:
- source: docs/decisions.md

SPEC, six documents:
- source: docs/advice.md — 4 constraints; implemented preview at b419a13, unapproved candidates and that preview's stated next coverage.
- source: docs/cs2.md — 3 constraints; existing automatic launch-chain, script-declaration and saved-video collection.
- source: docs/history.md — 5 constraints; existing history workflow, identity/schema, comparison, marks/reassessment and storage.
- source: docs/native-linux.md — 5 constraints; existing declaration-based platform/runtime scope, parsing and history compatibility.
- source: docs/rule-resolution.md — 2 constraints; implemented same-setting policy and report/history extension.
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md — 12 constraints; agreed direction distinguished from technical choices proposed for approval.

DOC, five documents:
- source: docs/advice-review.md — draft real-setup proposals, conditions, evidence limits and rollback; not approved or applied.
- source: docs/coverage.md — implemented coverage, dated inventory and source-reported verification history.
- source: docs/development.md — tooling and validation notes; offline-contract wording subordinate to the ADR's explicit network-requirement correction.
- source: docs/probes.md — historical Phase 0 findings, not new implementation work.
- source: docs/space-marine-2.md — retained collected facts, suspended v1 advice, unreviewed v2 and withdrawal verification.

## Cycle detection and excluded sources

The graph was built from every classification's cross_refs, keyed by normalized approved source paths. Each accepted edge was corroborated in its source text. Document-relative and repository-root-relative candidates were checked against the approved set, anchors were removed for node identity, and duplicate target edges were deduplicated. In particular, docs/sources.md in docs/phase1.md resolves from the repository root; catalog.md#offline-dxvk-nvapi-release-reference resolves from docs/phase3.md's directory.

Three-color DFS completed over 20 nodes and 48 directed edges, with a maximum observed DFS stack depth of 6, below the cap of 50. It found 5 back-edge cycles. Bounded simple-cycle enumeration additionally retained all 7 distinct directed cycles rather than losing cycles 2 and 7 because of DFS visitation order. Eight unique documents participate in those cycles.

Excluded from per-type extraction:
- source: docs/catalog.md — cycles 1 and 2; classification: classifications/catalog-288df684.json
- source: docs/large-pe.md — cycles 3, 4 and 5; classification: classifications/large-pe-5991b004.json
- source: docs/phase1.md — cycles 1, 2 and 6; classification: classifications/phase1-c2091a9b.json
- source: docs/phase2.md — cycles 3, 4, 5 and 7; classification: classifications/phase2-b4d9134c.json
- source: docs/phase3.md — cycles 1 and 2; classification: classifications/phase3-d56efcff.json
- source: docs/process-guard.md — cycle 4; classification: classifications/process-guard-a24f04ac.json
- source: docs/sources.md — cycle 1; classification: classifications/sources-8f540196.json
- source: docs/usage.md — cycles 2, 5, 6 and 7; classification: classifications/usage-f82ca853.json

Fifty external reference occurrences and 23 local reference occurrences outside the approved document set were excluded as graph edges. These include code, schema and example paths and unapproved documents; none were fetched or read transitively. PLAN.md's authority is asserted by the decision log but its contents were not approved input and were not inferred. No depth-limit or UNKNOWN/low-confidence blocker was needed.

Outside-cycle documents may mention the excluded documents. Only facts actually present in each eligible source were extracted; no linked cyclic content was recursively merged. Exclusion does not mean the excluded documents are absent, irrelevant or already satisfied.

source: classifications/*.json; docs/phase1.md:148; docs/phase3.md:199; docs/decisions.md:5-6; ../INGEST-CONFLICTS.md

## Existing behavior versus proposed direction

- Existing implementation is not a new backlog: automatic discovery/guarded assessment, bounded PE inspection, snapshots/history, native platform scoping, rule resolution and advice preview are recorded as implemented slices or historical follow-ups. Historical next-phase statements retain their original section scope rather than creating new work items.
  source: docs/decisions.md:64-327,355-371; docs/coverage.md:8-47; docs/advice.md:3-6; docs/probes.md:3-4
- The product direction is deterministic, LLM-free, version-aware whole-setup evaluation: assess relevant settings/interactions broadly, weight findings, then filter presentation. CS2, Space Marine 2 and latency examples do not delimit that scope. The source explicitly says the narrow implementation does not satisfy the governing design requirements yet.
  source: docs/decisions.md:407-458; docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md:9-47,221-255,333-403
- Declared networking is permitted as a corrected product requirement, not claimed implemented. Automatic retrieval, offline mode, the 24-hour cache, static definition packs, claim-level maintainer review, the shared resolver and selected-game runner-content boundary remain proposed design choices for separate approval. Unspecified HTTP implementation/timeouts/body limits are not filled in.
  source: docs/decisions.md:414-424; docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md:5-7,274-310,405-425
- Four advice candidates remain drafts; three matched the reported local setups. The saved-frame-generation v1 recommendation is explicitly withdrawn, its v2 has no active human approval, and historical snapshots retain their original results without restoring current approval. Software tests do not establish gameplay compatibility, performance gains or real launcher startup-chain coverage.
  source: docs/advice.md:23-38,51-60; docs/advice-review.md:3-7,86-108; docs/space-marine-2.md:3-22,115-126,151-171; docs/coverage.md:73-75
- Completed Phase 4 same-setting resolution does not become pending merely because the opening history-slice paragraph predates that separate follow-up. The same history document records the optional resolution extension; chronological wording and explicit follow-up scope are retained rather than arbitrarily picking a file by timestamp.
  source: docs/history.md:3-6,73-76; docs/decisions.md:313-327; docs/rule-resolution.md:16-46,81-97

## Conflict-pass results and gate

- LOCKED versus LOCKED: no candidates; all 20 classifications have locked=false. No locked decision was invented from a rule-review anecdote or the user's agreement to a direction.
- Ingest versus existing locked CONTEXT.md: not applicable in new mode; EXISTING_CONTEXT is empty.
- Competing PRD acceptance: none; PRD count is zero.
- ADR versus SPEC and other precedence checks: the eligible design and SPEC contracts retain their own historical/proposed scopes; no additional same-scope contradiction was auto-resolved. Explicit source withdrawals and scoped implementation evolution are not arbitrary recency tiebreaks.
- ADR versus DOC: one auto-resolution of the governing offline-only requirement, with both sources and the unchanged current implementation distinguished in the report.
- UNKNOWN/low-confidence: none.
- Cycles: 7 unresolved BLOCKERs across 8 documents. Navigation references are still references under the mandatory strict cycle rule; they were not silently waived.

source: classifications/*.json; ../INGEST-CONFLICTS.md; docs/decisions.md:329-353,373-389,407-458; docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md:5-7,413-425

Resolve the graph blockers through source/reference correction or an approved acyclic --manifest subset, regenerate classifications and rerun ingest. This run authorizes no downstream planning writes or routing. The six synthesis/report outputs are the only artifacts written; source documents, classifier JSON files and the codebase map remain untouched.
