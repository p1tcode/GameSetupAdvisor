---
status: resolved
trigger: "01-04 final shared validation failed in collection::tests::public_observer_entry_boundaries_use_only_isolated_fixture_environment; focused reproduction passed."
created: "2026-11-03"
updated: "2026-11-04T15:17:36Z"
resolved: "2026-11-04"
---

## Current Focus

bug_class: bohrbug under controlled environment; historical occurrence remains environment-sensitive, not a proven concurrency bug.
hypothesis: The observer-ordering test is non-hermetic because its TargetRunning-only oracle uses live procfs, where unrelated process metadata can correctly cause MissingInsight first.
test: Causal reversion, boundary matrix, ordering mutation, feature variants, stability sampling, and unchanged default shared gate are complete.
expecting: No further code or broad-gate rerun; the orchestrator reviewed and accepted the scoped non-GUI repair.
next_action: Archive this accepted investigation with the 01-04 closeout. The separately authorized final host-Wayland batch passed on 2026-11-04; no additional windows or tests are needed. Whole-phase human/product acceptance remains with later plans.
reasoning_checkpoint:
  hypothesis: The unit test conflates observer ordering with successful host-wide process visibility; a legitimate fail-closed MissingInsight result violates its unconditional TargetRunning assertion.
  confirming_evidence:
    - Identical focused binary passed without the owned process and failed with it at tests.rs:1946, left Some(MissingInsight), right Some(TargetRunning); parent failed at the original line 1883 in 0.01s.
    - ProcFs::process explicitly rejects more than 1024 command fields; scan discards incomplete snapshots before Guard::record can match the target. No production defect is demonstrated.
    - Synthetic HOME/XDG isolates configuration only; analyze_with_observer unconditionally constructs the real procfs guard. Existing real-guard native/Wine/desktop-lookalike lifecycle tests separately cover target detection.
  falsification_test: If the same over-limit-argv experiment still fails when only the test's guard source is deterministic, host coupling is not sufficient to explain the reproduced failure.
  fix_rationale: Separate the observer-ordering unit oracle from live process visibility through one private factory in the shared entry body. Public APIs always supply Guard::start; no environment flag, public injection, guard-policy change, serialization, retry, ignored test, or host bypass. Retain exact assertions and add unavailable-root and preflight-factory ordering checks.
  blind_spots: Original child stderr was not retained, so its precise environmental trigger cannot be reconstructed. Churn experiments did not establish a race. The production default is additionally checked through unchanged real-process lifecycle tests in the shared gate. Later native evidence is recorded separately below and does not recover historical stderr.
  candidate_causes:
    - code: Unconditional TargetRunning oracle in a non-hermetic observer unit test; stdout-only parent hid the child assertion.
    - environment: Unrelated same-user process exceeds a legitimate procfs collection limit; other visibility failures can have the same effect.
    - data: Fixture/discovery corruption was ruled out for the controlled reproduction by the exact late guard-reason assertion.
    - config: Feature mismatch ruled out for the controlled reproduction by use of the identical all-features executable.
  and_gate: Yes; the reproduced failure needs both live-host-dependent test construction and an unrelated process record that prevents a complete snapshot. The fix removes the coupling, not the fail-closed environmental protection.

## Symptoms

expected: The unchanged observer-entry test and the default shared validation gate should pass with synthetic isolated fixtures.
actual: The 01-04 final `python3 scripts/validate.py` run failed during `cargo test-all`: 135 of 136 library tests passed. The exact focused all-features observer-entry reproduction then passed.
errors: Assertion at src/collection/tests.rs:1883 in collection::tests::public_observer_entry_boundaries_use_only_isolated_fixture_environment. The parent reportedly logs only child stdout; inspect target/01-04-validation.log and the source for complete evidence.
timeline: Reported after 01-04's committed library/session/service extraction. The previous 01-03 shared gate passed. Causality is not established.
reproduction: Original `python3 scripts/validate.py` default test-parallel run; focused all-features observer-entry test passes. Preserve the original log and capture both child output streams in any diagnostic improvement.

## Historical Investigation Constraints

These applied during the investigation; the final disposition is recorded under Closeout Acceptance below.

- Project root /home/pit/Projects/GameSetupAdvisor; branch gsd/phase-01-desktop-assessment-workspace.
- All 01-04 task implementations are committed. Plan remains halted at final verification; 3/10 plans complete. Do not redo task commits or advance 01-05.
- No host-native windows, user-focus requests, host clipboard operations, user accessibility-tree inspection, package installs or desktop configuration changes during this investigation.
- Scope fixes to the identified test/component and demonstrated cause; do not weaken assertions, guards or evidence requirements, or mask failure by serializing the entire suite/retrying until green.
- Final host-Wayland replay is a separate, user-coordinated gate. A non-GUI fix cannot mark it passed or complete plan 01-04.

## Eliminated

- hypothesis: A deterministic 01-04 collector/service regression is required to cause the failure.
  evidence: The owning test and entry implementation are unchanged from 01-03; same binary passes control and fails only when an owned unrelated over-limit-argv process is present.
  timestamp: "2026-11-03T19:09:51Z"
- hypothesis: Fixture creation/discovery or all-features mismatch causes the controlled reproduction.
  evidence: Same all-features binary reaches the final guard.reason assertion; discovery, root creation, stages, and Blocked status all pass.
  timestamp: "2026-11-03T19:09:51Z"

## Evidence

- The 01-04 executor recorded the failed shared gate and successful focused reproduction in `.planning/phases/01-desktop-assessment-workspace/01-04-SUMMARY.md`; its status was halted at that checkpoint.
- timestamp: "2026-11-03T19:02:40Z"
  checked: Session resume, repository identity, instructions, and Phase-0 recall availability.
  found: Exact root /home/pit/Projects/GameSetupAdvisor and branch gsd/phase-01-desktop-assessment-workspace; initially clean working tree. CONTRIBUTING requires synthetic fixtures and the shared validation gate. Serena initial instructions loaded. No project skill directories, MemPalace CLI/tool, or .planning/debug/knowledge-base.md available.
  implication: No prior resolution candidate; investigate directly. Preserve default test semantics and deferred native Wayland gate. Do not modify phase state/contracts/summary.
- timestamp: "2026-11-03"
  checked: Original validation log, halted summary, complete observer-entry test, collection entry functions, guard/procfs implementation, Cargo aliases and validate.py.
  found: Original child failed in 0.01s but parent prints only stdout while --nocapture sends panic diagnostics to stderr. Test creates an inert copied sleep helper in a synthetic installation and demands TargetRunning from the real Guard::start. ProcFs returns MissingInsight for incomplete same-user process records and aborts the whole snapshot before matching targets. Shared test command is --locked --workspace --all-features; validator does not invoke check_desktop.py.
  implication: Diagnose via actual child stderr, not assumed concurrency. Only synthetic HOME/XDG and owned inert processes are needed. Native commands remain deferred.
- timestamp: "2026-11-03"
  checked: Debug routing prerequisites and agent skills.
  found: No per-test coverage for SBFL and no rr executable; agent-skills query returned no configured skills. Common-pattern candidates are async/timing, environment, and swallowed error diagnostics. Concurrency checklist finds no shared fixture mutation or lock deadlock in this test, but procfs enumeration can overlap unrelated process exit.
  implication: SBFL skipped (no per-test coverage); use bounded sampling and differential controlled reproduction without changing test parallelism.
- timestamp: "2026-11-03T19:04:49Z"
  checked: Diagnostic-only patch and 10 fixed-count default-concurrency all-feature library runs, nice priority 10 and CARGO_BUILD_JOBS=2.
  found: All 10 runs passed 136/136 library tests; logs /tmp/opencode/observer-entry-shared-test/baseline-01.log through baseline-10.log. No behavior/assertion/parallelism changes, only parent status/stdout/stderr reporting. No desktop unit tests or GUI launches in library tests.
  implication: Not a resolved failure or sufficient fix evidence. Use controlled process churn to test the environment branch instead of retrying the broad gate until green.
- timestamp: "2026-11-03T19:05:28Z"
  checked: 30 fixed focused samples during low-rate owned /usr/bin/true spawn/exit churn.
  found: 30/30 passed while 173 owned helpers exited; no diagnostic failure. Logs /tmp/opencode/observer-entry-shared-test/churn-01.log through churn-30.log. The worker-suite neighbors use short-lived isolated resource-limit children and fork/exit cleanup, not environment mutation or fixture sharing.
  implication: Low-rate churn did not reproduce; this does not prove or disprove the narrow stat/cmdline process-exit window. One bounded tighter-overlap experiment is warranted, not indefinite repetition.
- timestamp: "2026-11-03T19:06:31Z"
  checked: 100 fixed focused samples during a bounded fork/reap experiment.
  found: 100/100 passed; 8000 owned forked children were reaped. Logs /tmp/opencode/observer-entry-shared-test/fork-exit-001.log through fork-exit-100.log. No source behavior changed.
  implication: Process-exit concurrency has no direct confirming evidence; do not diagnose or repair a procfs race. Investigate a deterministic environment counterexample to the test's host-isolation assumption instead.
- timestamp: "2026-11-03T19:08:17Z"
  checked: Single-variable control versus an owned ready-handshaken /usr/bin/python3 sleeper with 1025 synthetic arguments, same all-feature test executable.
  found: Control PASS. With the owned process present, FAIL at the original parent line 1883; newly visible stderr identifies tests.rs:1946, left Some(MissingInsight), right Some(TargetRunning). All earlier child assertions passed. Owned process terminated/reaped. Logs /tmp/opencode/observer-entry-shared-test/argv-control.log and argv-over-limit.log.
  implication: Confirmed test-isolation/oracle defect, not a production guard failure. This is a deterministic reproduction of the named failing test, but original unrecorded stderr prevents proving its historical trigger was the same procfs limit.
- timestamp: "2026-11-03T19:09:51Z"
  checked: Real-guard held-out coverage and shared-gate safety review; evidence timestamps.
  found: Existing desktop_worker_contract and check_collection/check_inspection retain strict real TargetRunning, cancellation, no-later-open and resource-limit assertions. Shared gate runs CLI/descriptor-worker/synthetic lifecycle only, not a GUI tracer. Earlier provisional timestamps were corrected to actual owned-log mtimes (or ISO date when only day was known).
  implication: Do not weaken or edit real-guard behavior/tests to fix an observer-ordering unit oracle. Shared gate is safe to run once the scoped fix is causally verified; native Wayland remains pending.
- timestamp: "2026-11-03T19:13:11Z"
  checked: cargo fmt-check; focused all-feature observer-entry test; fixed argv boundary matrix.
  found: Formatting PASS; focused test 1/1 PASS; 5/5 PASS with owned helper at 4, 1023, 1024, 1025, and 1029 command fields. Driver /tmp/opencode/observer-entry-shared-test/argv_matrix.py; fixed-argv-*.log preserve outputs. All owned helpers terminated/reaped.
  implication: The corrected unit oracle is independent of both within-limit and over-limit unrelated metadata. Revert/reconfirm and mutation checks still required before accepting.
- timestamp: "2026-11-03T19:13:41Z"
  checked: Revert-and-reconfirm using patch to restore the original live-helper fixture while retaining diagnostics and the production-default delegation.
  found: Focused control PASS; identical argv matrix now 3/5 PASS and 2/5 FAIL. Fields 1023 and 1024 passed; 1025 and 1029 failed with Some(MissingInsight) versus Some(TargetRunning), matching the deterministic reproduction. Logs reverted-argv-*.log.
  implication: The fixture correction, not diagnostics or the unchanged public delegation, removes the failure. Reapply and verify before the shared gate.
- timestamp: "2026-11-03T19:14:10Z"
  checked: Reapplied deterministic fixture with the identical focused command and five-case argv matrix.
  found: Focused 1/1 PASS; matrix 5/5 PASS again (reapplied-argv-*.log), including both over-limit inputs that failed on fixture revert. No test assertion was relaxed. Neither Stryker nor cargo-mutants is installed/configured.
  implication: Revert/reconfirm passes; mutation tooling degrades explicitly to skipped, with an additional hand-seeded factory-order mutation to check oracle strength.
- timestamp: "2026-11-03T19:14:54Z"
  checked: Hand-seeded ordering mutant moved CheckingGame after guard construction in the private shared entry body.
  found: Exact focused test FAIL (exit 101), child panic tests.rs:1933, 'observer must precede guard startup'. Log /tmp/opencode/observer-entry-shared-test/mutant-order.log.
  implication: The strict regression oracle kills an actual boundary-order defect, not merely a crash/no-crash smoke test. Restore the mutant before further validation.
- timestamp: "2026-11-03T19:15:39Z"
  checked: Restored ordering; focused no-default-features test; 10 fixed-count all-feature default-concurrency library samples; final source diff.
  found: No-default focused PASS 1/1. All 10 all-feature library runs PASS 136/136 (1360 test executions, zero failures). Logs no-default-features.log and fixed-library-01.log through fixed-library-10.log. git diff --check clean. Only collection entry module, owning test, and debug log changed; all original status/reason/evidence/stage assertions remain.
  implication: Stability and feature variants pass. No production guard, worker, resource, schema, dependency, phase state/contract/summary, or native code changed. Default shared gate is the remaining self-verification step.
- timestamp: "2026-11-03T19:16:33Z"
  checked: Single unchanged default python3 scripts/validate.py run under nice -n 10 / CARGO_BUILD_JOBS=2; automatic completion notification, then full log review.
  found: Validation passed (all). cargo test-all passed 136 library + 37 integration tests, zero failures/ignored. Formatting, check-all, strict Clippy/rustdoc, all-feature binaries, unprivileged CLI, PE fixtures, 18 settings cases, real synthetic inspection/collection lifecycles, and both cargo-deny gates passed. Strict desktop-named lookalike target detection and accepted descriptor workers passed; cancellation prevented later opens (inspection 110ms, collection 116ms). Only existing system-deps duplication and unused fuzz license exception warnings remain. Log /tmp/opencode/observer-entry-shared-test/shared-validation.log.
  implication: Shared-gate blocker is self-verified against default parallel semantics, not replaced by a focused pass. Do not rerun the successful broad gate. Native Wayland and whole-phase acceptance are still pending.
- timestamp: "2026-11-03T19:16:33Z"
  checked: Serena reference search and final ownership/protected-surface review.
  found: Private analyze_observed_with_guard is called only by the unchanged public default with Guard::start and its owning test. No public/CLI/env injection exists. Diff contains only two collection source/test files plus this debug log. No active custom git hook path; normal git commit will be used without bypass flags.
  implication: No production private-host bypass or guard-policy weakening. Scope is the demonstrated observer-entry test owner; phase contracts/state/summary remain untouched.
- timestamp: "2026-11-03T19:18:04Z"
  checked: Exact root/branch assertions, explicit two-file staging, normal git commit, and post-commit status.
  found: Scoped fix committed as 3be21fda6b75e694b6edbaee8ab33aa3a5ba47e9 (fix(01-04): isolate observer boundary test from host procfs). Only this debug log remains to persist. No --no-verify, force-staging, branch/worktree change, reset/stash/clean, push, or runtime configuration change used.
  implication: Automated guardrail accepted; human confirmation still required. Session remains active rather than resolved. Plan 01-04 summary remains halted and final native Wayland replay remains pending.

## Resolution

root_cause:
  - Observer-entry unit test uses the live host-wide procfs scanner despite claiming isolated fixtures, and requires exactly TargetRunning.
  - An unrelated process can legitimately invalidate the bounded snapshot first (demonstrated with over-limit argv), yielding MissingInsight; stdout-only parent diagnostics concealed the underlying assertion. Historical precise trigger is unavailable.
fix: Public analyze_with_observer delegates its unchanged entry body to a private construction-time guard factory and always supplies Guard::start. The observer unit test uses existing synthetic blocked guard, keeps exact stage/status/reason/no-evidence assertions, adds public unavailable-root and factory/root/order assertions, and reports child status/stdout/stderr. No guard/process/resource policy changed.
verification:
  target_test: { result: pass, evidence: "fixed and reapplied matrices each 5/5; unavailable-root and exact blocked/stage/reason assertions retained" }
  mutation_check: { result: skipped, reason_if_skipped: "No Stryker/cargo-mutants configured or installed; no package installation allowed", mutant_killed: "Supplementary manual factory-order mutant killed by observer-before-start assertion" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, evidence: "Replaced live test helper with deterministic guarded entry construction; no production branch deleted; exact original assertions retained and boundary assertions added" }
  adjacent_tests: { result: pass, suites_run: ["cargo test-all (136 library + 37 integration)", "check_unprivileged.py", "generate_pe_fixtures.py --check", "check_settings.py (18)", "check_inspection.py", "check_collection.py", "cargo check-all/lint/doc-check", "root and fuzz cargo-deny"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, evidence: "original fixture 3/5 versus reapplied 5/5 at same argv boundaries" }
  guardrail_verdict: accepted
  stability: "10/10 default-concurrency all-feature library runs; 1360 cases, zero failures"
  feature_variants: "focused all-features and no-default-features both pass"
  shared_gate: "nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/validate.py — PASS (all), one run after causal verification"
  native_wayland: "Separate final evidence: orchestrator's authorized 2026-11-04 default/strict host-Wayland batch passed 2/2; see resolved/wayland-tracer-attribute.md and 01-04-SUMMARY.md. Not run by this observer investigation."
oracle_type: specified (observer stages precede actual root resolution/preflight; blocked guard admits no evidence and preserves exact typed reason).
files_changed: [src/collection/mod.rs, src/collection/tests.rs]
commit: 3be21fda6b75e694b6edbaee8ab33aa3a5ba47e9
acceptance: Orchestrator reviewed the scoped diff and accepted the automated evidence; public analyze_with_observer still supplies Guard::start. This is not a human visual, keyboard, Orca or menu review.

## Historical Human Verification Checkpoint

The following was the original checkpoint, superseded by Closeout Acceptance below:

- Review the recorded causal experiment and successful default shared-gate log; confirm the scoped observer-entry fix or report any remaining occurrence. No pointless repeat of the successful default gate is requested.
- Native Wayland replay is **still pending** and must be coordinated separately with the user; no host-native windows, focus requests, clipboard/links, accessibility enumeration, or real game/user configuration inspection occurred in this debugging session.
- Keep 01-04-SUMMARY status halted, STATE/ROADMAP/REQUIREMENTS and phase contracts unchanged, all whole-phase requirements pending, and no 01-05 execution. The orchestrator owns phase acceptance after final native validation.
- Do not move this session to resolved/ or append a resolved knowledge-base entry until human confirmation.

## Reproduction Recipe

The durable counterexample is independent of the scratch driver: compile/run the exact named all-feature library test normally, then repeat while one owned `/usr/bin/python3 -c "import time; print('ready', flush=True); time.sleep(30)"` child is alive with 1025 extra `synthetic` argv entries. Use an empty environment for that helper, wait for its ready line with a bounded timeout, and terminate/reap it in a finally block. Capture both output streams. The original fixture fails with `Some(MissingInsight)` versus `Some(TargetRunning)`; the corrected fixture passes. No real game, GUI, or user configuration is needed.

- Focused command: `nice -n 10 env CARGO_BUILD_JOBS=2 cargo test --locked --all-features --lib collection::tests::public_observer_entry_boundaries_use_only_isolated_fixture_environment -- --exact --nocapture`
- Exact boundary driver: `nice -n 10 python3 /tmp/opencode/observer-entry-shared-test/argv_matrix.py target/debug/deps/gamesetupadvisor-2f459a7f6a7f1bdf <label>`
- Driver tests 0/1019/1020/1021/1025 extra args, corresponding to 4/1023/1024/1025/1029 NUL-split fields (the existing limit is 1024). Fixed: 5/5. Original fixture restored: 3/5 (both over-limit cases fail). Reapplied: 5/5.
- The scratch driver/logs are supplementary; root cause, assertions, results, and the recreation recipe are persisted here. Archival was held until orchestrator acceptance.

## Closeout Acceptance — 2026-11-04

- The orchestrator reviewed commit `3be21fd` and accepted the private construction-time seam and retained real-guard behavior. Commit `642f2dd` preserves the original checkpoint. WINDOWS 21 was already fixed on resume and remains fixed.
- The prior actual `nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/validate.py` passed: 136 library and 37 integration tests, remaining checks and both dependency gates. Closeout read the retained `shared-validation.log` and verified commit ancestry; it did not rerun the gate or any test.
- The independent native-driver repair `d2a7b4d` and the orchestrator's explicitly authorized final Wayland batch now pass. The native details belong to `wayland-tracer-attribute.md` in this resolved directory and the plan summary, not to this observer test's causal evidence.
- Archive as resolved on factual orchestrator acceptance and automated results. The original shared failure's precise stderr/trigger remains unavailable; neither a proven historical procfs race nor a human UI review is claimed. Plan 01-04 can close; all six whole-phase requirements remain pending and 01-05 is a separate dispatch.
