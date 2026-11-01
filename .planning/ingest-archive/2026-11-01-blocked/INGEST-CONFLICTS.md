## Conflict Detection Report

### BLOCKERS (7)

[BLOCKER] Cross-reference cycle 1 — Catalog, Phase 1, sources and Phase 3
  Found: docs/catalog.md -> docs/phase1.md -> docs/sources.md -> docs/phase3.md -> docs/catalog.md. Each edge resolves to an approved source; the repo-root-relative docs/sources.md reference and catalog anchor are normalized, not discarded.
  source: docs/catalog.md:7; docs/phase1.md:148; docs/sources.md:85; docs/phase3.md:199; .planning/intel/classifications/catalog-288df684.json; .planning/intel/classifications/phase1-c2091a9b.json; .planning/intel/classifications/sources-8f540196.json; .planning/intel/classifications/phase3-d56efcff.json
  Expected: An acyclic reference set before these documents can be synthesized. These four documents are excluded from per-type extraction; precedence does not resolve reference cycles.
  source: /home/pit/.config/opencode/agents/gsd-doc-synthesizer.md:113-122
  → Break the reference cycle, or reduce the approved set through --manifest; regenerate classifications and rerun ingest. Do not route the partial intel or write destination planning documents while blockers remain.

[BLOCKER] Cross-reference cycle 2 — Catalog, Phase 1, usage and Phase 3
  Found: docs/catalog.md -> docs/phase1.md -> docs/usage.md -> docs/phase3.md -> docs/catalog.md.
  source: docs/catalog.md:7; docs/phase1.md:4; docs/usage.md:29; docs/phase3.md:199; .planning/intel/classifications/catalog-288df684.json; .planning/intel/classifications/phase1-c2091a9b.json; .planning/intel/classifications/usage-f82ca853.json; .planning/intel/classifications/phase3-d56efcff.json
  Expected: These approved documents must not participate in a directed reference cycle. All four are excluded from per-type extraction, including this cycle not exposed as a separate DFS back edge.
  source: /home/pit/.config/opencode/agents/gsd-doc-synthesizer.md:113-122
  → Break this cycle or reduce input through --manifest, then regenerate classifications and rerun ingest. A precedence override or navigation-link interpretation is not an automatic waiver.

[BLOCKER] Cross-reference cycle 3 — Large PE and Phase 2
  Found: docs/large-pe.md -> docs/phase2.md -> docs/large-pe.md.
  source: docs/large-pe.md:79; docs/phase2.md:23,122,124; .planning/intel/classifications/large-pe-5991b004.json; .planning/intel/classifications/phase2-b4d9134c.json
  Expected: Reciprocal approved-document references must be resolved before either member is synthesized. Both documents are excluded from per-type extraction.
  source: /home/pit/.config/opencode/agents/gsd-doc-synthesizer.md:113-122
  → Break the reciprocal reference or select an acyclic subset through --manifest, regenerate classifications and rerun ingest.

[BLOCKER] Cross-reference cycle 4 — Large PE, Phase 2 and process guard
  Found: docs/large-pe.md -> docs/phase2.md -> docs/process-guard.md -> docs/large-pe.md.
  source: docs/large-pe.md:79; docs/phase2.md:3; docs/process-guard.md:82; .planning/intel/classifications/large-pe-5991b004.json; .planning/intel/classifications/phase2-b4d9134c.json; .planning/intel/classifications/process-guard-a24f04ac.json
  Expected: No synthesis on this cyclic set. All three documents are excluded from per-type extraction.
  source: /home/pit/.config/opencode/agents/gsd-doc-synthesizer.md:113-122
  → Break this cycle or reduce input through --manifest, then regenerate classifications and rerun ingest; fixing only the direct large-PE/Phase-2 cycle is insufficient.

[BLOCKER] Cross-reference cycle 5 — Large PE, Phase 2 and usage
  Found: docs/large-pe.md -> docs/phase2.md -> docs/usage.md -> docs/large-pe.md.
  source: docs/large-pe.md:79; docs/phase2.md:9; docs/usage.md:150; .planning/intel/classifications/large-pe-5991b004.json; .planning/intel/classifications/phase2-b4d9134c.json; .planning/intel/classifications/usage-f82ca853.json
  Expected: No synthesis on this cyclic set. All three documents are excluded from per-type extraction.
  source: /home/pit/.config/opencode/agents/gsd-doc-synthesizer.md:113-122
  → Break this cycle or reduce input through --manifest, regenerate classifications and rerun ingest. Recheck all cycles, not just one reciprocal pair.

[BLOCKER] Cross-reference cycle 6 — Phase 1 and usage
  Found: docs/phase1.md -> docs/usage.md -> docs/phase1.md. The usage reference targets the launch-option-grammar-and-precedence anchor in the same approved Phase 1 document.
  source: docs/phase1.md:4; docs/usage.md:66; .planning/intel/classifications/phase1-c2091a9b.json; .planning/intel/classifications/usage-f82ca853.json
  Expected: Anchors do not create separate graph nodes or remove a reciprocal reference. Both documents are excluded from per-type extraction under the strict cycle rule.
  source: /home/pit/.config/opencode/agents/gsd-doc-synthesizer.md:113-122
  → Break the reciprocal reference or choose an acyclic subset through --manifest, then regenerate classifications and rerun ingest.

[BLOCKER] Cross-reference cycle 7 — Phase 2 and usage
  Found: docs/phase2.md -> docs/usage.md -> docs/phase2.md.
  source: docs/phase2.md:9; docs/usage.md:178; .planning/intel/classifications/phase2-b4d9134c.json; .planning/intel/classifications/usage-f82ca853.json
  Expected: These approved documents must not participate in a directed reference cycle. Both are excluded from per-type extraction, including this cycle not exposed as a separate DFS back edge.
  source: /home/pit/.config/opencode/agents/gsd-doc-synthesizer.md:113-122
  → Break the reciprocal reference or reduce input through --manifest, then regenerate classifications and rerun ingest. All seven blockers must be resolved before routing.

### WARNINGS (0)

None. No PRD sources or competing PRD acceptance variants were classified.
source: .planning/intel/classifications/*.json

### INFO (1)

[INFO] Auto-resolved: ADR > DOC on the governing network restriction
  Found: The development guide describes an offline runtime contract; the decision log explicitly corrects the earlier network restriction and permits declared network access without approving telemetry or private configuration uploads.
  source: docs/development.md:14-16; docs/decisions.md:414-417
  Note: ADR > DOC selects the decision log for the governing product requirement. context.md attributes that correction and preserves the original guide as historical wording, not an ongoing prohibition. Existing offline behavior is not rewritten into implemented networking: the design remains for separate approval, and the current binary still uses embedded knowledge without requests. No source document is changed and no recommendation receives approval.
  source: docs/decisions.md:421-424; docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md:5-7,49-50,413-417; docs/advice.md:79-80; .planning/intel/context.md
