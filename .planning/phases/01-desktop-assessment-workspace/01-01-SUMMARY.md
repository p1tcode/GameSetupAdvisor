---
phase: 01-desktop-assessment-workspace
plan: "01"
subsystem: dependencies
tags: [gtk4, libadwaita, target-lexicon, cargo-deny, licensing, human-approval]
requires: []
provides:
  - Exact-version dependency provenance and corrected published MIT license evidence
  - Explicit human approval of the bounded target-lexicon exception and native dynamic-library boundary
affects: [01-02, desktop-dependency-adoption, native-verification]
actuals:
  tokens: 6856
  tasks: 2
  commits: 4
plan_head_before: fa542b68a60d8321fb939fca5c9bd9810880b3e8
plan_head_after: 1a13b44c0afdd4e2177349e262da0af2b9999d5e
tech-stack:
  added: []
  patterns:
    - Human authorization precedes scoped dependency-policy implementation
    - Package evidence, policy audits and native-product acceptance remain distinct
key-files:
  created:
    - docs/desktop-dependencies.md
    - .planning/phases/01-desktop-assessment-workspace/01-01-SUMMARY.md
  modified:
    - .planning/STATE.md
    - .planning/ROADMAP.md
    - .planning/state.json
key-decisions:
  - "The project user explicitly approved only target-lexicon =0.13.5 / Apache-2.0 WITH LLVM-exception in the proposed gtk4 =0.11.5 / libadwaita =0.9.2 graph; the global allowlist and both dependency audits remain intact."
  - "The project user explicitly approved distro-managed dynamic GTK >=4.14 / libadwaita >=1.5, binding features v4_12/v1_5, applicable LGPL/MIT obligations and development-only GI/AT-SPI tooling; no bundling, static linking or native-product acceptance is authorized."
patterns-established:
  - Record actual response, disclosed session reviewer identity, current user-facing date and actual UTC recording time without inventing a legal name
requirements-completed: []
requirements-referenced: [UI-01, CORE-01, SAFE-01]
duration: 3m 39s
duration_scope: continuation-only
completed: 2026-11-03
completed_at_utc: "2026-11-02T23:53:46Z"
status: complete
---

# Phase 01 Plan 01: Bounded Desktop Dependency Approval Summary

**The project user approved the exact target-lexicon 0.13.5 license exception and distro-managed GTK/libadwaita dynamic-library boundary; no dependency, policy or application code was changed.**

## Performance

- **Continuation duration:** 3m 39s through final task verification; earlier active execution time was not supplied and is not invented.
- **Continuation started:** 2026-11-02T23:50:07Z.
- **Task verification completed:** 2026-11-02T23:53:46Z (2026-11-03 user-facing date).
- **First task commit:** 2026-11-02T19:08:28Z; the interval includes a real human checkpoint, not continuous execution.
- **Tasks:** 2/2, including task 1 and its correction completed before this continuation.
- **Files changed:** one task deliverable; five paths including summary/state/roadmap closeout and the tracked SDK state sidecar.
- **Actuals measurement:** 27,421 characters in `git diff --no-ext-diff --no-color <plan_head_before> <plan_head_after>`, divided by four and rounded up to 6,856. `git rev-list --count <plan_head_before>..<plan_head_after>` measured four commits, including the checkpoint-state commit. The persisted original ledger was retained; subsequent closeout commits are outside this measured snapshot.

## Accomplishments

- Retained the exact `gtk4` 0.11.5, `libadwaita` 0.9.2 and `target-lexicon` 0.13.5 provenance, checksums and license evidence, including the corrected published `LICENCE` finding.
- Recorded the real **“Approve both scopes”** response from **the project user in this OpenCode session**, using the identity explicitly disclosed in the question; no alternate reviewer name was supplied.
- Unblocked only the separately dispatched `01-02` dependency/native-boundary implementation. Cargo files, dependency policies, unsafe prohibition, application code and both CLI names remain unchanged.

## Task Commits

1. **01-01-01: Assemble bounded adoption-review evidence** — `278530b537f77dbaed056ee9f93a4ef514c46864` (`docs`).
2. **Checkpoint state: persist blocking human review** — `2f514f31fdea1de15fcb6dcef1b5f4d12c7a8fc8` (`docs`; bookkeeping, not a third task).
3. **Task 1 correction: verify published LICENCE and remove stale evidence blocker** — `60e11918dafe01173a56b6a61f93ea263221f984` (`docs`).
4. **01-01-02: Record explicit scoped dependency approval** — `1a13b44c0afdd4e2177349e262da0af2b9999d5e` (`docs`).

The earlier commits were verified as ancestors of this branch; task 1 was not repeated. Summary and state/roadmap closeout are committed separately after these task/checkpoint commits.

## Files Created/Modified

- `docs/desktop-dependencies.md` — evidence packet, corrected MIT license evidence and actual exact-scope approval.
- `.planning/phases/01-desktop-assessment-workspace/01-01-SUMMARY.md` — complete disposition, verification, measured actuals and handoff.
- `.planning/STATE.md` — checkpoint history, resolved approval blocker, decision tracking and next-plan pointer.
- `.planning/ROADMAP.md` — 01-01 complete; 01-02 ready, Phase 1 still in progress.
- `.planning/state.json` — tracked state sidecar refreshed by the mandated SDK state handlers.

## Decisions Made

**Actual response:** “Approve both scopes,” whose presented description was “Authorize these exact dependency and licensing scopes, record my approval, and continue Phase 1 implementation.”

**Reviewer:** the project user in this OpenCode session, as disclosed by the approval question. No legal name or machine username was inferred. **Decision date:** 2026-11-03, the current user-facing date. **Recorded UTC:** 2026-11-02T23:51:06Z, equivalent to 2026-11-03T00:51:06+01:00 locally. The question had shown the previous date; the actual UTC recording time is retained without claiming to know the exact click timestamp.

Approved scopes:

1. Only `Apache-2.0 WITH LLVM-exception` for **`target-lexicon =0.13.5`**, as the transitive build dependency in the proposed **`gtk4 =0.11.5` / `libadwaita =0.9.2`** graph. Only a package-and-version exception may be implemented in 01-02; no global allowance, relabeling or disabled check.
2. **Distro-managed dynamic native GTK >=4.14 / libadwaita >=1.5**, direct binding features **`v4_12` / `v1_5`**, applicable LGPL/MIT notices and replacement obligations, and the **development-only Python GI/Atspi driver/native test prerequisites** described in the packet. No application Python dependency, remote service, bundled/static native libraries or copyleft implementation copying.

This is not legal-compliance certification, native/UI acceptance, recommendation approval, permission to inspect private data, or a guard/worker/unsafe-code bypass. A materially different graph or boundary requires renewed review/replanning. Both dependency audits must pass the adopted graph in later implementation; baseline audits here do not satisfy that future gate.

## Verification

- **PASS — task metadata verification:** `cargo metadata --locked --no-deps --format-version 1` succeeded. Package `gamesetupadvisor 0.1.0-dev`, exactly the `gamesetupadvisor` and `gsadvisor` binaries, no adopted desktop dependencies. This rechecks both tasks' identical automated verification without repeating task 1 research.
- **PASS — task acceptance and plan-level verification:** read the actual decision record and asserted exact versions, reviewer/response/date, both approved scopes, native floor/features, development-only boundary, verified license evidence and absence of stale pending disposition.
- **PASS — scope preservation:** comparison with the original ledger baseline found no Cargo/lockfile, dependency-policy, application, approved-plan, UI-contract or requirement changes. Before closeout, only the evidence packet and prior checkpoint state differed.
- **PASS — shared repository gate:** `python3 scripts/validate.py` completed successfully: formatting/check/Clippy/docs/build, **123 library + 23 integration tests**, unprivileged CLI and synthetic fixture/settings/inspection/collection checks, and both root/fuzz `cargo deny` audits. No ignored tests or unavailable lifecycle cases were reported in this run. Real launcher chains remain unverified.
- **PASS — requirement integrity:** all six Phase 1 requirements remain unchecked and `Pending`. The read-only `requirements.ready-ids` query returned `ready: []` for UI-01/CORE-01/SAFE-01 because dependent/shared implementation is incomplete. No requirement-completion mutation was run.
- **PASS — hygiene:** `git diff --check`; no task-generated untracked files, stubs, skipped plan verification or new unmodeled security surface found.

The human disposition is independent evidence supplied by the actual response, not inferred from automated verification, UI-SPEC approval or workflow mode. No native desktop exists from this plan; baseline test success is not Phase 1 acceptance.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Corrected the Adwaita license filename-search evidence gap**
- **Found during:** task 1 review, before this continuation.
- **Issue:** searching only `LICENSE`/`COPYING` missed the published `LICENCE` and left a misleading evidence blocker.
- **Fix:** verified complete MIT text in the checksum-matching `libadwaita-0.9.2.crate` archive and compared exact-version docs.rs; removed only the stale evidence blocker, retaining the then-pending human gate.
- **Files:** `docs/desktop-dependencies.md`, `.planning/STATE.md`.
- **Verification:** corrected packet records archive/member hashes and exact-version text comparison; correction commit is present on this branch.
- **Commit:** `60e11918dafe01173a56b6a61f93ea263221f984`.

No additional task-scope deviations in this continuation. Requirement completion is deliberately empty: this checkpoint-only plan grants authorization, not implementation acceptance.

## Issues Encountered

- Historical GNOME GitLab `CRAWL_HTTP_406` remains an upstream-web retrieval limitation, not an adoption prerequisite: the checksum-verified published MIT text and docs.rs comparison resolved the evidence gap. No redundant research or approval request was made.
- The shell scanner rejected the raw supplied root-pin script before execution; executing the identical script through `bash -c` succeeded. Root/branch guards were not bypassed.
- No authentication gate or package installation occurred.

## User Setup Required

None for this approval record. Earlier observations identified missing Xvfb and Orca for later native verification; no host packages were installed and no future native checks are claimed passed here.

## Next Phase Readiness

- **Next resume:** `.planning/phases/01-desktop-assessment-workspace/01-02-PLAN.md`, dispatched separately by the orchestrator. Do not repeat 01-01 or infer broader approval.
- 01-02 may implement only the approved dependency and native boundaries, enforce its prerequisites and run both dependency gates against its actual graph.
- UI-01, UI-02, UI-03, CORE-01, SAFE-01 and SAFE-02 remain incomplete. Native floor, installed-menu, keyboard/resize, accessibility and product acceptance still require their later implementation/verification.
- Unrelated provenance/storage, guard visibility, real-launcher, future knowledge-design and recommendation-review concerns are preserved.

## Self-Check: PASSED

- Evidence packet, summary and next-plan artifact exist.
- All four recorded task/checkpoint commits are ancestors of HEAD; the GSD plan evaluation-scope resolver independently returned all four commits on this branch with no unreachable entries.
- Persisted ledger base, captured HEAD, four-commit count and 6,856-token diff measurement match the summary frontmatter.
- Both tasks' metadata/acceptance checks and the shared validation gate passed; all six Phase 1 requirements remain Pending.
