---
status: investigating
trigger: "01-05 Task 2 latest isolated X11 lifecycle fails discovery-dismissal traversal; unavailable accounting and standalone regression failure cleanup also remain incomplete."
created: "2026-11-04"
updated: "2026-11-04T18:57:12Z"
---

## Current Focus

bug_class: concurrency (native observation); bohrbug (accounting and failure cleanup)
hypothesis: Original dismissal/construction observer defects and bookkeeping/cleanup defects have controlled local repairs. Remaining guard-positive GLib IPC failure occurs during full-tree Library refresh and is not yet causally classified (destroyed object vs timeout/other IPC).
test: Next continuation must inspect trusted AT-SPI/GDBus error identity or positively observed owned subtree replacement at observe() refresh; never dump error payloads or broadly retry child-count exceptions.
expecting: A bounded deterministic refresh transition reproduction distinguishes stale-object IPC from unexpected API failure before another fix.
next_action: Add a bounded private-X11 refresh probe at observe() generation wait (line1008) -> Observer._snapshot child-count (447), recording only allowlisted IPC classification and whether a previously owned parent still lists the failing node; reproduce controlled subtree replacement before choosing a fix. Keep unexpected errors fatal. Do not rerun guard unchanged or request host windows.
last_verified_reasoning_checkpoint:
  hypothesis: Worker observer validates post-exec argv before distinguishing the owned fork image, so observing the normal pre-exec child causes Unexpected application child before hardening can be checked.
  confirming_evidence:
    - Latest full run passes discovery but assessment-keep fails exactly wait_worker argv assertion at 588, before get-NoNewPrivs at 593.
    - Deterministic new contract fails at that same assertion for both legal pre-exec PGID phases, then expects the actual four-argument worker image and hardening before pidfd ownership. Unexpected argv/executable/parent/group controls remain rejected.
  falsification_test: No pidfd owner or signal may be created for the fork image; a non-parent argv/image or unowned parent/group must still raise, not be retried as a generic missing worker.
  fix_rationale: Recognize only the exact launched parent image and argv during fork-to-exec, within the existing deadline; after exec require every original worker identity/hardening check. Do not bypass or reorder production dispatch.
  blind_spots: Prior native failure omitted argv contents by design, so its exact pre-exec payload is not recoverable. The deterministic ordering defect is directly reproduced. No broad unknown-child or API-error suppression is introduced.
  candidate_causes:
    - code: post-exec assertions applied to a fork-visible process before exec.
    - environment: scheduler permits procfs observation between fork and exec.
  and_gate: Yes; observer timing and the unhandled known pre-exec phase.
candidate_causes:
  - code: full-tree refresh traversal may span replaced library children (not yet proven for the remaining IPC error).
  - environment: live-node timeout/other AT-SPI IPC failure can also produce atspi_error/1.
and_gate: Pending for remaining refresh failure; typed domain/code alone cannot distinguish these branches. Prior dismissal/order/accounting/cleanup controls remain valid.

## Authorization

The user selected **Continue repair (Recommended)** when asked to authorize a fresh focused repair pass on the remaining lifecycle-test failure, accounting and cleanup, using non-GUI and isolated X11 checks only. This authorizes bounded local repair; it does not authorize host-Wayland windows, native keyboard input or new packages.

## Symptoms

expected: All six actual isolated X11 lifecycle scenarios pass, required unavailable cases report distinctly and fail, and intentionally failing standalone worker regressions clean up every owned helper.
actual: Latest lifecycle run: 6 exercised / 1 failed / 0 unavailable, exit 1; discovery-keep-quit fails. X11 guard passes 7/7. Shared gate passes 136 library + 48 integration tests; 23 non-GUI driver contracts pass. These do not establish the failing lifecycle case.
errors: GSA_TEST_FAILURE=Exception;driver_lines=955,810,664,422,371,413. Driver line 413 calls get_child_count while observing dialog dismissal; exception payload is intentionally hidden.
timeline: Task 2 WIP fd2b648 follows RED a164bd1. Three prior task-local repairs handled fixture/tree-bound setup, strict lint and asynchronous action sensitivity. Latest discovery failure then halted further repair. Task 1 remains verified (implementation 9720ae6, verified transition 27419ec).
reproduction: Retained target/01-05-task2-lifecycle-x11-final.log is authoritative; earlier lifecycle log passed discovery but failed other cases. Do not rerun until green as a substitute for diagnosis.

## Related Required Repairs

- WINDOWS 31: required missing positives currently count as ordinary failures; preflight exceptions can precede summaries. Add distinct unavailable accounting without passing skips or zero-case success.
- WINDOWS 32: standalone worker regression passed its normal run but needs owned-process cleanup when a deliberately broken parent-death boundary makes its final assertion fail. Add cleanup before any mutation experiment.
- WINDOWS 30 keyboard/default/Escape/focus/overflow and quit-error backstop remain separate native-human acceptance, not satisfied by API property settings.

## Constraints

- Root /home/pit/Projects/GameSetupAdvisor; branch gsd/phase-01-desktop-assessment-workspace. All existing implementations are committed; preserve history and original plan ledger.
- Only non-GUI and explicitly isolated Xvfb/X11 tests, with synthetic fixtures/private D-Bus/AT-SPI/PID-scoped bounded observation. No host windows, focus requests, real accessibility/clipboard/links, desktop configuration, package installs or privilege escalation.
- Preserve real production worker/guard behavior, early dispatch, unchanged resource/environment limits, evidence/fixture assertions and typed API failures. No broad exception swallowing, arbitrary bound increases, fake test hooks, or retry-until-green.
- No mutation experiment that can leave an owned worker alive before a reliable finally/RAII cleanup guard is in place.
- Plan 01-05 remains halted at 1/2 tasks; phase stays 4/10. Do not start 01-06. Repaired X11 evidence is not host-Wayland acceptance.

## Evidence

Timestamp correction (2026-11-04T18:51:24Z): Earlier agent-entered event timestamps after the initial 18:17:21Z preflight were incorrect. They are not measured timings. The authoritative retained-log mtimes listed in the final evidence below supersede them; command durations inside logs remain actual measured results. No total implementation-duration claim is made.

- Current 01-05-SUMMARY.md sections Task 2 Implementation WIP, Deferred Issues and Repair Limit, and Pending Coordinated Host Batch contain the exact prior checks and limits.
- Relevant retained logs: target/01-05-task2-lifecycle-x11-final.log, target/01-05-task2-guard-x11.log and target/01-05-task2-validation.log.
- timestamp: 2026-11-04T18:17:21Z
  checked: Resume preflight and knowledge-base availability.
  found: Exact git toplevel and branch match authorization; checkout initially clean. Serena instructions loaded. No project-local skills or debug knowledge-base file found; no MemPalace MCP search is registered.
  implication: Resume existing two-entry session without redoing Task1 or altering phase status; use fresh causal evidence rather than a prior-resolution assumption.
- timestamp: 2026-11-04T18:25:00Z
  checked: Entire driver, driver contracts, desktop worker contracts, native close wiring, fixture loader, and shared gate.
  found: No configured agent skills or MemPalace CLI. No per-test coverage, so SBFL skipped. Native keep uses asynchronous dialog close; driver polls entire tree immediately. 4096 invalid registrations each emit a gap. Registry rejects nonregular files and uses NONBLOCK, so a FIFO/blocking-open fixture would not exercise supported behavior. Unavailable is currently len(unittest.skipped), no explicit unavailable exception. Rust test kills/reaps its Python parent then asserts worker death with no orphan cleanup guard.
  implication: No production change justified yet. Concurrency checklist: non-atomic tree read and action/destruction order overlap; no lock deadlock found. Shared gate has no desktop-window launcher; a Rust test change will justify one final run after targeted checks.
- timestamp: 2026-11-04T18:25:00Z
  checked: Current official AT-SPI/Adwaita/Python/Linux docs (Context7 plus GNOME/man7).
  found: get_child_count returns GError on exception; DEFUNCT means backing widget destroyed; Adw closed signals successful close. pidfd signals bind identity; subreaper adopts descendants and can wait for them. Local versions atspi 2.62.1, GTK 4.24.1, Adwaita 1.10.0.
  implication: Preserve raised API failures; prefer targeted positive close evidence, pidfd/finally cleanup, and explicit subreaper reaping over raw PID kills.
- timestamp: 2026-11-04T18:31:00Z
  checked: One isolated X11 discovery run with diagnostic-only change and unchanged production SHA ebabec90.
  found: 1 exercised / 0 failed / 0 unavailable in 9.632s. This reproduces the historical variability, not a repair. AT-SPI source collapses D-Bus errors into atspi_error/IPC; get_state_set returns DEFUNCT even for failed GetState RPC, so DEFUNCT alone is not a sufficient close oracle.
  implication: Do not accept this pass or use broad exception/DEFUNCT swallowing. Diagnose with bounded sampling and a positively observed parent-child removal if supported.
- timestamp: 2026-11-04T18:40:00Z
  checked: Fixed three-sample unchanged X11 diagnostic batch, and separate owned stale-object probe.
  found: Three runs passed (9.685s/9.489s/9.552s, each 1/0/0). Probe observes both ALERT and LABEL heading objects. At 0.4s after real Keep, cached descendants return -1 child count; this diagnostic is not acceptance and shows destruction, not the historical IPC type. Two earlier probe setup failures were heading-cardinality mistakes, not product failures.
  implication: Historical failure still not exactly attributed; do not retry to establish repair. Standalone cleanup can be fixed independently while discovery needs targeted transition evidence.
- timestamp: 2026-11-04T18:45:00Z
  checked: Targeted Rust parent_death tests after owned cleanup change.
  found: 2 passed / 0 failed / 5 filtered in 0.05s. Real desktop worker still dies after actual parent SIGKILL. Intentional inert stopped orphan survives parent death, then catch_unwind exercises RAII cleanup; pinned identity is gone and /proc entry reaped before emergency cleanup; unrelated owned sleep stays alive.
  implication: Cleanup covers the failed-assertion path without altering PDEATH, early dispatch or worker limits. Now test fail direction with the Drop call removed; explicit emergency cleanup makes that mutant safe.
- timestamp: 2026-11-04T18:53:00Z
  checked: Cleanup fail-direction and restored full worker target; discovery transition probes.
  found: Missing Drop call causes the exact new unwind test to fail (1 failed, explicit emergency cleanup ran before assertion). Restoring it gives 7/7 worker contracts. Forced read-after-native-removal fails original dismissal traversal with negative child count; terminal-registration-boundary probe passes, so bulk-tree timeout is not established. Cargo's worker test rebuilt the same production sources with SHA b7a05d96 (feature/build profile output), not a code change.
  implication: WINDOWS32 has causal failing/passing controls and owned fallback safety. Discovery repair targets demonstrated destructive-read ordering without pretending to know the historical unrecorded IPC message.
- timestamp: 2026-11-04T19:00:00Z
  checked: Targeted discovery with positive ancestor-removal observation and post-Keep registration-open coordination.
  found: Actual X11 1/0/0 in 9.821s; native Keep dismisses, later real registration opens occur, second discovery-specific confirmation quits; no later registration/game-content opens and fixtures unchanged. Existing entire-tree privacy checks still run before native actions; no API exceptions are caught in removal observation.
  implication: Driver-only fix avoids querying destroyed dialog descendants and strengthens continued-work evidence. Requires new boundary contracts, controlled reversion, and full lifecycle/guard gates before local acceptance.
- timestamp: 2026-11-04T19:08:00Z
  checked: Display/bus-free driver contracts after dismissal/accounting/typed-diagnostic changes.
  found: 35 passed (all original 23 retained plus 12 new). Cases cover holes/persistent branch/negative counts/foreign PID/API failures; mixed success/failure/unavailable/forbidden skip; missing preflight; zero tests; negative guard/backend cases; transport spoofing and typed error privacy. No GI initialization, native window or host tree inspection.
  implication: Explicit unavailable remains unsuccessful, with unavailable cases excluded from exercised count. Unexpected setup errors report one failure plus all unexecuted cases unavailable. Need mutation and real full-suite evidence next.
- timestamp: 2026-11-04T19:12:00Z
  checked: Full isolated X11 lifecycle after targeted dismissal change.
  found: 6 exercised / 1 failed / 0 unavailable, 27.973s, exit1; new failure is first confirmation response assertion (driver 743->664), not dismissal child-count. Five other cases pass, with four workers and worker-failure case. Guard not run due failing prerequisite.
  implication: Current local suite NOT accepted. Revise semantic readiness, preserving failure visibility rather than retrying unchanged. No host permission escalation or shared-gate rerun.
- timestamp: 2026-11-04T19:17:00Z
  checked: Confirmation test-first control, driver mutation controls, and native dismissal counterfactual.
  found: Heading-only readiness fails the new contract before fix; complete heading+native responses passes. 36/36 contracts pass; 10/10 in-memory fix-site mutants killed, then 36/36 restored. Reverting only dismissal observation to legacy recursive traversal under the same forced real-widget-removal schedule fails (4.552s, exit1); targeted parent removal passes (9.912s, exit0), with real continued registration opens and quit. Scoped Rust test Clippy passes.
  implication: Both construction and destruction observation races have causal fail-direction evidence. Stryker unavailable/not applicable; equivalent hand-seeded owner-specific controls used. No production source or worker hardening mutation.
- timestamp: 2026-11-04T19:24:00Z
  checked: Next full lifecycle and new worker-start contract.
  found: 6/1/0 in 32.284s, exit1. Discovery now passes; assessment-keep fails at worker argv observation before hardening. No guard run. New owner-scoped pre-exec contract fails twice at the same original argv assertion (parent and worker PGIDs), with invalid argv/ownership cases rejected. Real missing-tool preflight independently returns 0 exercised / 0 failed / 6 unavailable, exit1, without any native launch.
  implication: Keep this failed run explicit; final local acceptance not yet achieved. Narrowly handle the demonstrated expected fork image; do not weaken worker identity checks or treat unexpected children as successes.
- timestamp: 2026-11-04T18:51:24Z
  checked: Final owner-specific controls and actual full isolated X11 suites.
  found: 39/39 display-free contracts pass; 14/14 hand-seeded Python mutants killed and 39/39 restored. Full lifecycle passes 6 exercised / 0 failed / 0 unavailable in 45.263s, exit0 (log mtime 18:48:13Z). All four active workers, real failure-with-dialog-open, continued discovery/assessment and unchanged fixtures observed. Guard is 7 exercised / 1 failed / 0 unavailable in 37.992s, exit1 (18:48:51Z): positive tracer fails at Library refresh generation polling, GLibError domain atspi_error code1, driver_lines=1078,1002,456,405,447. Other six guard negatives/abort cases pass.
  implication: Native lifecycle repair is locally exercised, but aggregate acceptance is REJECTED by adjacent guard signal. New error is on unchanged generic full-tree refresh traversal, not the targeted dismissal path. No retries, exception swallowing, phase closeout or host batch is justified. Preserve a focused refresh observation diagnosis as the next continuation.
- timestamp: 2026-11-04T18:51:24Z
  checked: Authoritative log mtimes and scope audit.
  found: Initial typed discovery pass 18:21:03Z; forced destructive traversal failure 18:28:44Z; cleanup target 18:27:42Z, RED 18:28:05Z, restored 7/7 18:28:13Z; targeted discovery 18:32:27Z; driver contracts 18:36:46Z; first full failure 18:38:11Z; confirmation RED 18:39:41Z; native revert RED 18:40:35Z / reapply GREEN 18:40:53Z; second full failure 18:42:33Z; worker-start RED 18:45:49Z. Earlier mistakenly entered timestamps are superseded by these actual filesystem records. Only driver, driver tests, standalone worker tests, decisions and this debug file changed. No active custom Git hooks, no production source changes.
  implication: Preserve genuine chronology and failed runs without fabricated timing. Shared gate was inspected: no native desktop-window launch; synthetic CLI/worker/collection checks and existing process-guard scans only. Run it once for the Rust test change, not as a substitute for the failed guard suite.
- timestamp: 2026-11-04
  checked: One final reviewed shared gate and display-free stability sampling.
  found: scripts/validate.py passes all checks, 136 library + 49 integration tests (7 desktop-worker), strict fmt/check/lint/rustdoc/build, synthetic settings/inspection/collection lifecycle and both dependency gates. Existing dependency warnings unchanged. Display-free suite passes 100 repetitions / 3900 contracts / 0 failures in 1.504s. No additional positive GUI suite rerun.
  implication: Independent Rust cleanup repair is verified and commit-ready; shared success does not erase the actual guard-positive refresh IPC failure. Aggregate guardrail remains rejected.
- timestamp: 2026-11-04T18:57:12Z
  checked: Final negative accounting, scoped commits and protected-path audit.
  found: Strict unavailable-backend negative passes 1/0/0, exit0, 3.253s; missing-tool preflight remains 0/0/6, exit1. Scoped commits ffc2346 (owned unwind cleanup) and 453a380 (observer/accounting plus contracts/decisions) were created with explicit file staging and normal hooks on the authorized root/branch. src/, manifests, state/roadmap/requirements, approved 01-05 plan/summary and deferred-items are unchanged. Original ledger remains 65a4185a75b321f7e67796f5566b0b1ee0f11ef4.
  implication: Preserve verified local repairs without claiming aggregate acceptance. No archive/knowledge-base resolution or human rubber-stamp; return the failing adjacent guard signal and exact next investigation.

## Eliminated

- hypothesis: A dialog heading alone establishes complete native confirmation readiness.
  evidence: Actual first full run passed heading assertion but lacked required response controls; the heading-only contract failed before the readiness fix and passes with both native actions required.
  timestamp: 2026-11-04T18:53:45Z
- hypothesis: Recursive full-tree polling is a safe dismissal oracle across widget destruction.
  evidence: Forced real Keep/removal scheduling makes a validated descendant child-count become -1 and the legacy observer fail; targeted ancestor-removal observation passes the same controlled scenario without traversing that branch.
  timestamp: 2026-11-04T18:53:45Z

## Resolution

root_cause: Confirmed harness defects are non-atomic recursive dismissal observation, heading-only confirmation readiness, post-exec worker assertions applied to the known fork image, missing distinct unavailable accounting/preflight summaries, and missing owned orphan cleanup on assertion unwind. The historical opaque IPC payload cannot be recovered. Newly observed guard-positive refresh GLib IPC error remains undiagnosed and blocks aggregate acceptance.
fix: Targeted owned ancestor removal, complete native response readiness, post-Keep registration-open proof, strict pre-exec observation before worker handoff, explicit unsuccessful unavailable accounting, safe typed diagnostics, pidfd/subreaper/RAII standalone cleanup. No production changes.
verification:
  target_test: {result: pass, scope: "isolated lifecycle 6 exercised / 0 failed / 0 unavailable; accounting and cleanup controls"}
  mutation_check: {result: pass, method: "14/14 hand-seeded Python mutants plus missing Rust Drop cleanup killed; Stryker not configured"}
  no_op_deletion: {result: pass, deletion_justified_by_rca: true, detail: "recursive dismissal observation replaced by positive owned branch-removal evidence; no production/assertion/coverage deletion"}
  adjacent_tests: {result: fail, suites_run: ["39 Python contracts", "100 repetitions / 3900 test executions", "7 worker contracts", "shared gate: 136 library + 49 integration", "X11 guard: 7 exercised / 1 failed / 0 unavailable"]}
  revert_and_reconfirm: {result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, detail: "native forced dismissal interleaving, heading-only readiness, unavailable counters and owned cleanup controls; historical opaque IPC subtype not retroactively recovered"}
  guardrail_verdict: rejected
  rejected_signal: "4 adjacent tests: guard-positive Library refresh raises GLibError atspi_error/1"
  independent_cleanup: "accepted locally: real hardened worker death, inert surviving orphan unwind/reaping, unrelated helper unaffected, missing-Drop fail direction, 7/7 contracts and shared gate"
oracle_type: specified (Task2 native lifecycle; truthful required-case counters; owned cleanup on every exit), derived (pidfd identity and bounded observer contracts).
files_changed: [scripts/check_desktop.py, tests/test_desktop_driver.py, tests/desktop_worker_contract.rs, docs/decisions.md]
commits: ["ffc2346: owned standalone cleanup", "453a380: lifecycle observer and unavailable accounting"]

## Current Verification and Handoff

- Latest native positive suites used the real Cargo-test-built desktop executable SHA-256 `b7a05d96068e6cfb164b2c7a22ba0e8497b5a6af06336a8af52ea71e657ec839`: lifecycle **6/0/0**, 45.263s; guard **7/1/0**, 37.992s. The normal-bin build in the shared gate restored SHA `ebabec90bcf0311efc1b576fe7b16ca992ec755c9ea30ee16fb1578b929f4c96`; no product source changed. Do not claim the final normal-build positive suites were rerun.
- Actual missing-tool preflight: **0/0/6**, exit1, no native launch. Actual isolated strict-unavailable-Wayland negative: **1/0/0**, 3.253s, exit0, unchanged fixture, normal-bin SHA ebabec90. A valid negative is not an unavailable positive.
- No production PDEATH/worker/guard mutation occurred. Unwind control observes the owned stopped orphan gone/reaped before emergency fallback; unrelated helper remains alive. Descendant reaping has a bounded warning path; immediate-parent Child::wait retains the usual kernel-uninterruptible-process limitation. No such limitation was observed and no known owned helper was left alive.
- No host windows, input injection, user configuration reads, compositor changes, new packages, nested agents, history rewrite or phase-status edits. Task1 continuity and original ledger are intact; Task2 remains WIP, phase4/10 and all whole-phase requirements pending. No 01-06.
- **NOT ready for a host batch.** After the refresh blocker is locally diagnosed and a full required native suite passes, the orchestrator must separately obtain fresh authorization for lifecycle and guard on `--backend wayland --wayland-display host` (6 + 7 scenarios/application launches). Keyboard/default/Escape/focus/overflow and quit-error backstop remain human_needed; no manual rubber-stamp requested for internal tests.

Authoritative retained logs: `target/01-05-debug-lifecycle-x11-verified.log`, `target/01-05-debug-guard-x11-verified.log`, `target/01-05-debug-validation.log`, `target/01-05-debug-driver-contracts-final.log`, `target/01-05-debug-driver-mutations.log`, `target/01-05-debug-driver-stability.log`, `target/01-05-debug-cleanup-red.log`, `target/01-05-debug-worker-green.log`, `target/01-05-debug-discovery-revert-red.log`, `target/01-05-debug-discovery-reapply-green.log`, `target/01-05-debug-confirm-red.log`, `target/01-05-debug-worker-observation-red.log`, `target/01-05-debug-unavailable-preflight.log`, `target/01-05-debug-negative-accounting.log`. Diagnostic-only scripts remain under `/tmp/opencode/gsa-discovery-probe.py` and `/tmp/opencode/gsa-driver-fail-controls.py`; neither changes production behavior or is an acceptance substitute.
