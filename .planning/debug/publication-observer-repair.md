---
status: awaiting_human_verify
execution_status: checkpoint
goal: find_and_fix
verification_scope: display_free_observer_only
parent_debug_session: publication-observer-local
automatic_continuations_allowed: false
native_launch_budget: 0
trigger: "Repair observer (Recommended)"
created: "2026-11-05T08:57:21Z"
updated: "2026-11-05T09:53:42Z"
---

## Current Focus

hypothesis: Observer lifetime and error-preservation defects are repaired and verified locally. The native collector's real integration and product response-publication cause remain unverified.
test: Final25 focused tests and65 inherited tests pass;5 distinct fix-site bad variants fail with baseline/restoration passing. Two exact-archive baseline controls reproduced the diagnosed defects before edits. Zero native launches.
expecting: Return OBSERVER REPAIR VERIFIED LOCALLY with accepted guardrail limited to display_free_observer_only;not DEBUG COMPLETE for the product or native acceptance.
next_action: Commit this metadata checkpoint and RETURN. The only next action is a user/orchestrator decision on separately coordinating/authorizing a bounded native diagnostic. No job,native launch or automatic follow-up is scheduled.
native_launches: 0
jobs_in_progress: 0
local_repair_complete: true
native_verification_authorized: false
reasoning_checkpoint:
  hypothesis: The archived collector outlives the driver's TemporaryFile and loses the reader exception;outer finalization can then mask the primary observation failure.
  confirming_evidence:
    - Prior actual-driver delayed-reader control observes ValueError in consume195 after sink closure;ordering-only scratch join-before-close removes it without suppressing the intentional RuntimeError.
    - Prior parser,privacy,EOF,pipe and closed-sink faults collapse into the same finalizer signature;finite scratch reader/primary/secondary preservation separates them.
  falsification_test: Regressions must fail if finalization moves outside the sink lifetime or if secondary collector failure replaces the original primary error. Parser/privacy/EOF/pipe/startup faults must stay fatal and cleanup must remain complete.
  fix_rationale: Give the diagnostic context an explicit owner INSIDE the live log context and exit it only AFTER application/worker cleanup. Keep reader reduction independent of the sink,join/cancel it with bounded nonblocking reads,then publish finite data on the owning thread. Preserve primary exceptions while recording finite secondary and reader failures independently.
  blind_spots: Local inert processes do not exercise actual GTK/AT-SPI/Wayland stderr or presentation;historical initiating native failure is unknown. Native integration stays pending.
  candidate_causes:
    - code: improper log/reader ownership and discarded/masked exception information.
    - environment: legal thread scheduling leaves unread pipe data at sink disposal.
    - data: malformed/private/incomplete stderr is an independent fatal branch,not a reason to accept missing evidence.
  and_gate: Yes for lifetime failure—pending reader work AND closed sink. Lossy exception handling separately conflates this and other failures.

## Explicit Authorization — 2026-11-05

The orchestrator asked: “Apply the diagnosed observer repair and verify it locally?” The user selected **Repair observer (Recommended)**: “Fix reader/log lifetime and finite reader/primary/secondary error reporting, with real-process regression controls. Keep desktop probes pending.”

This permits the narrow persistent test-observer repair and local verification. It grants zero native launches. The original3/3,publication1/1 and local-diagnosis1/1 budgets remain consumed; this explicit repair does not restart them. Return the local repair result or blocker before any further desktop probe or product change.

## Causal Basis

- `.planning/debug/publication-observer-local.md`, commit1d9f989, records the completed diagnosis and exact scratch provenance.
- Actual-driver delayed-reader control: TemporaryFile closes before the archived outer collector finalizer joins its reader; pending consume writes to the closed sink and raises ValueError.114ms,zero records. A scratch join-before-close ordering change alone gives115ms,no reader failure,one synthetic frame/cleanup record,and the intentional primary RuntimeError remains fatal.
- Reader catch discards the original error; finalization can replace the independent observation exception. Finite scratch preservation successfully retained separate reader/primary/secondary slots without payload leakage.
-13 actual-driver control oracles,1 adapter control and4 error-boundary checks passed. All13 emitter children were reaped/identities absent,pipes closed,threads joined and fixtures unchanged. Zero native launches.
- Six controlled faults produce the exact historical signature. The historical initiating native error is still unknown; neither the diagnosis nor this repair proves the product presentation/export cause.
- Original failed artifacts under `/tmp/opencode/gsa-publication-failed/` and local controls under `/tmp/opencode/gsa-publication-local/` must remain byte-identical. Exact paths/hashes are in the parent record; verify before reuse.

## Repair Contract

- Make the observer own reader/sink disposal order explicitly. Prevent use-after-close and thread/pipe leaks without waiting forever, truncating input into success, weakening native deadlines or extending workers.
- Preserve original primary exceptions when cleanup/collector also fail; retain bounded allowlisted reader stage/type and secondary error facts. Every unexpected failure remains fatal. Never emit raw messages,protocol addresses/IDs,paths,argv,locals or unbounded exception contexts.
- Add persistent regression tests exercising the real subprocess/capture/driver boundary, including delayed reader,parser/privacy/EOF/pipe faults,primary-plus-secondary failure,startup failure and cleanup. Avoid parser-only or implementation-mirroring tests as substitutes for integration.
- Verify the focused observer tests and inherited display-free driver tests. Meaningful targeted mutation or scratch revert/reapply controls must show both original defects return. No GTK/AT-SPI/Wayland/X11/window/compositor launch or native suite.
- Preserve product binary SHA256 `ebabec90bcf0311efc1b576fe7b16ca992ec755c9ea30ee16fb1578b929f4c96`; no product rebuild needed. Native collector integration remains pending until separately authorized and actually observed.
- Product full host lifecycle remains6/4/0;guard7/0/0. Phase4/10,01-05 Task2WIP and human/backstop gaps remain. Local observer verification is not plan or product acceptance.

## Ownership and Boundaries

- Root `/home/pit/Projects/GameSetupAdvisor`; branch `gsd/phase-01-desktop-assessment-workspace`; clean ate2ed15de99d37f9bcbc3ade1e32e98315067df2e before authorization metadata.
- Allowed owners: this record; a repaired diagnostic observer under `scripts/`; its regression tests under `tests/`; minimal justified integration/error-transport changes to `scripts/check_desktop.py` and `tests/test_desktop_driver.py`; a relevant `docs/decisions.md` implementation note if warranted. Keep the repository's existing conventions and CONTRIBUTING guidance.
- No Rust/product source,manifest/dependency,worker/resource/environment/guard boundary,phase contract/SUMMARY/WINDOWS/state/handoff,parent-debug or unrelated changes. Orchestrator owns status reconciliation; preserve all20 ingested documents and prior work.
- Real helper processes must be synthetic,display-free,owned and reliably cleaned on every fault. No private user data,unrelated app/process interaction,host input/clipboard/links,packages,privilege escalation or compositor/settings changes.
- Use patch,/tmp/opencode,exact root/branch checks,normal hooks and scoped commits. No reset/stash/clean,force staging,branch/worktree changes,push or nested agents.
- No automatic follow-up beyond this focused local repair. If a required boundary cannot be preserved or a larger design decision is needed,checkpoint the precise blocker.

## Evidence

- timestamp: 2026-11-05T08:57:21Z
  checked: Explicit repair selection and checkout.
  found: User authorized the diagnosed observer repair and local regression verification; checkout clean ate2ed15d. Desktop probes remain pending.
  implication: Implement only this observer repair; preserve all prior exhausted budgets and product acceptance limits.

- timestamp: 2026-11-05T09:02:23Z
  checked: Exact root/branch/status,new observer path absence and archive/control/product hashes.
  found: Clean atfb754df6af195da684fc3ad46274a2cfd98bc711. Planned observer script/test paths absent. Failed wrapper/contracts and four prior control sources match their recorded complete SHA256 values;product remains ebabec90. No job/native launch/build. CONTRIBUTING and shared gate reviewed:validate.py is Rust/build/product-execution focused,so it is outside this explicitly display-free Python-only scope;focused local Python gates and diff checks will be reported rather than claiming that shared gate ran.
  implication: Proceed only with allowed observer/integration/test/decision owners. Keep all prior artifacts and parent debug records immutable. Use manually minimized fault cases and hand-seeded Python mutations;no PBT/Stryker package installation.

- timestamp: 2026-11-05T09:12:34Z
  checked: Exact archived actual-driver baseline controls,re-run only into NEW /tmp/opencode/gsa-publication-repair/baseline-{closed-sink,snapshot-and-invalid}.log before driver edits.
  found: Closed-sink107ms produces consume195 ValueError/no frames/no publication and masks original RuntimeError. Snapshot-plus-parser106ms also masks RuntimeError with finalizer AssertionError and loses reader/secondary slots. Both reproduce the old signature,remain failure exit1,and independently reap the emitter/join reader/close pipe and2 watchers/preserve fingerprints. Original archive/control files untouched.
  implication: RED baseline for both demonstrated defects is retained in this repair scope;these are synthetic local controls,not native/publication acceptance.

- timestamp: 2026-11-05T09:24:22Z
  checked: Implemented owner design,optional driver seam and syntax/scope check.
  found: Diagnostic context is explicitly passed through driver private launch/session/observe calls and nested inside its TemporaryFile,not installed with global Popen/source rewriting. It exits after owned cleanup,joins/cancels a nonblocking reader,then publishes only fixed tokens on the owner thread;reader never touches the sink. Reader/primary/secondary facts have finite stage/type/context schemas,strict outer validation and no raw payloads. Diagnostic cleanup actions retain errors without skipping other owners or masking primary. Default observer/readiness/worker deadlines remain unchanged. Python syntax and diff checks pass. New inert fixture/test owners were absent before creation.
  implication: Run actual-driver display-free regressions and strengthen any uncovered edges before accepting this local-only repair. Native collector integration remains untested.

- timestamp: 2026-11-05T09:28:47Z
  checked: First persistent focused suite (14 tests,2.374s).
  found:13 pass;one collision oracle fails because Python correctly retains the original RuntimeError as context of the OSError cleanup failure. The test had expected only [OSError];implementation retains [OSError,RuntimeError] while preserving original primary identity. Corrected that overly narrow oracle to demand both kinds/stage. Existing delayed-reader,parser/privacy/EOF/pipe,held-writer cancellation/startup and schema controls pass. Added independent no-primary fatal-error/live-producer publication/thread-start-handoff/provenance/complete-success controls;no native launches.
  implication: Do not discard legitimate exception context to green the test. Expanded suite now explicitly checks no-primary failures remain fatal,no wait-for-EOF from live producers,and missing/forged diagnostic evidence cannot pass.

- timestamp: 2026-11-05T09:34:26Z
  checked: Expanded persistent focused suite and inherited driver contracts.
  found:20/20 focused tests pass in2.624s;65/65 inherited tests pass in0.032s. Real emitters cover no-primary failure,live-producer publish without EOF wait,thread-start failure before driver handoff,delayed reader,privacy/parser/EOF/pipe failures,held-writer cancellation and primary-plus-cleanup collision. Source changes after this point are additional focused tests only:stream limit±1/EOF neighbors,idempotent fixed tokens,original deadline/action/error identity and explicit private entrypoint/config/hash validation.
  implication: Final focused run is justified by new controls;inherited driver gate need not be repeated unchanged. Guardrail still needs fix-site kill/reversion evidence and final no-op/scope audit. All evidence remains display-free;native/product cause unconfirmed.

- timestamp: 2026-11-05T09:43:52Z
  checked: Full expanded persistent focused suite and diff check.
  found:25/25 tests pass in2.617s,including real process cleanup,stream±1/EOF neighbors,live publication without EOF wait,original action/deadline/error identity,explicit entrypoint/config/hash routing and strict transport. git diff --check passes. No native launch or product execution.
  implication: Target/adjacent gates are green locally;mutation/reversion still required before acceptance.

- timestamp: 2026-11-05T09:44:36Z
  checked: Five bounded in-memory fix-site mutation/reversion controls in new scratch;mutations.log retained.
  found: Sink-close-before-finalize,secondary-masks-primary,reader-stage-discarded and cancellation-omitted each fail their regression and pass before/after restoration. Success-launders-error SURVIVED: its test supplied only an error record,so the separate missing-cleanup guard also rejected it and masked removal of the intended guard. No source repair weakening;strengthened the test with otherwise-complete positive cleanup evidence plus the error record,isolating the error/exit-code constraint. Mutant cancellation uses test-owned rescue before return;no owned helper/thread is left.
  implication: Guardrail is not yet accepted. Rerun that one mutant and the modified focused suite;do not hide the initial weak-oracle survivor or rerun unrelated gates.

- timestamp: 2026-11-05T09:46:42Z
  checked: Hardened fifth mutation and final focused suite;mutations-transport-hardened.log and focused-hardened.log.
  found: Otherwise-complete cleanup evidence plus an error record now kills the success-launders-error mutant;its baseline/restored oracle both pass. Final25/25 focused tests pass in2.626s. All5 distinct hand-seeded fix-site mutants are now killed and each baseline/restoration passes;initial survivor retained honestly. Inherited65/65 remains current and was not rerun. No Stryker configured for this Python-standard-library suite;these are explicitly hand-seeded controls,not a Stryker result. No native run or product rebuild.
  implication: All applicable guardrail signals pass for display_free_observer_only. Remaining native/product acceptance is NOT included in this verdict. Proceed to scoped commit/checkpoint,not a desktop probe.

- timestamp: 2026-11-05T09:51:25Z
  checked: Final diff/no-op/privacy/ownership audit,Python syntax,protected paths,archive/control/product hashes and hook configuration.
  found: All original readiness/action/worker/guard/fingerprint/privacy/deadline checks remain;diagnostics are optional and ordinary driver callers retain default behavior. Only allowed observer/driver/test/decision/debug owners changed. Source/manifests,inherited tests,parent debug records and phase/state owners unchanged. Product SHA remains ebabec90. Failed wrapper/contracts and all4 prior local-control sources retain their exact hashes;the prior15-log bundle still hashes to b50c0f4b33ab81c420523b85c86dfa393f1917f46519936ddbc52a08700518f2. Syntax and git diff --check pass;no active custom hooks. No product executable/worker/native display was launched and no job remains in progress.
  implication: Scoped fix commit may proceed with normal hooks. Local accepted verdict must not be promoted to native integration,product repair or Task2/phase acceptance.

- timestamp: 2026-11-05T09:53:42Z
  checked: Scoped normal-hook fix commit and working-tree status.
  found:05bc915c4b6558cf9766e1fbca1b1c594b34e642 commits exactly the diagnostic observer,driver integration,focused tests,inert fixture and decision note. Only this new debug record remains dirty. No active custom hooks,no source/test/native job in progress,and no parent/phase reconciliation edits. All code hashes correspond to final verified sources.
  implication: Persist this checkpoint with the exact fix hash and return local-only verification. Await separate native coordination;do not resolve/archive parent product debug or mark Task2/phase complete.

## Resolution

root_cause: diagnosed observer sink-lifetime race and lossy/masking error transport
fix: Explicit optional diagnostic configuration/context inside the driver's log lifetime;reader reduces bounded stderr independently of the sink,owner joins/cancels after process cleanup and publishes fixed tokens;finite reader/primary/secondary errors preserve primary identity and fatality,with strict outer transport/provenance validation. No global Popen/source rewriting or product behavior change.
verification:
  scope: display_free_observer_only
  target_test: {result: pass, detail: "25/25 final focused tests,2.626s;delayed reader,actual-driver/process ownership,parser/privacy/partial EOF/pipe/startup/thread-start faults,primary-secondary collision,live publish,held-writer cancellation,bounds and transport."}
  mutation_check: {result: pass, method: "5 hand-seeded in-memory Python fix-site mutants killed;Stryker not configured/not run", initial_survivor: "success-launders-error survived a confounded oracle;strengthened with valid cleanup evidence and killed on targeted rerun."}
  no_op_deletion: {result: pass, deletion_justified_by_rca: false, detail: "Additive explicit optional ownership replaces no product behavior;no readiness/action/worker/guard/privacy/deadline requirement deleted or weakened. Fatal diagnostics cannot pass as missing evidence."}
  adjacent_tests: {result: pass, suites_run: ["65/65 existing driver contracts,0.032s", "25/25 focused observer contracts,2.626s"], unrun: "Shared Rust/build/product gate and native suites are outside explicit local-only Python verification scope;no equivalent pass claimed."}
  revert_and_reconfirm: {result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, detail: "Exact archived baseline before edits reproduces both defects;in-memory close-before-finalize and secondary-masks-primary reversions each fail the persistent actual-driver regression,restored code passes. Other3 fail-direction controls also baseline/red/restore pass. No git stash/reset/revert or source mutation on disk."}
  guardrail_verdict: accepted
  verdict_limit: observer_local_only;native integration/product lifecycle/manual acceptance remain pending
files_changed: [scripts/check_desktop.py,scripts/diagnose_wayland_publication.py,tests/test_wayland_publication.py,tests/fixtures/desktop/publication_emitter.py,docs/decisions.md,.planning/debug/publication-observer-repair.md]
fix_commit: 05bc915c4b6558cf9766e1fbca1b1c594b34e642
native_verification: pending separately coordinated explicit authorization;not covered by local guardrail acceptance
oracle_type: specified (fatal errors,privacy,original deadlines,owned cleanup,zero native launches);derived (context disposal order,pipe EOF,identity/reaping,and primary-versus-secondary exception semantics)

## Final Local Evidence and Limits

- Commands actually exercised: `python3 -B -m unittest discover -s tests -p test_wayland_publication.py -v` (latest25/25,2.626s) and existing `test_desktop_driver.py` (65/65,0.032s,once after meaningful driver changes).
- Final focused suite includes10 actual-driver synthetic scenarios (9 emitter processes and1 non-executable startup negative) plus7 direct-capture emitter cases. Each real emitter is reaped/known identity absent;readers joined/pipes closed. Actual-driver cases close2 real inotify watches and preserve synthetic fixture fingerprints. Startup/thread-start and reader cancellation paths are included. No real inspection worker or Assess action is reached.
- New logs under `/tmp/opencode/gsa-publication-repair/`: `baseline-closed-sink.log`, `baseline-snapshot-and-invalid.log`, `focused-first.log`, `focused-expanded.log`, `focused-final.log`, `focused-hardened.log`, `inherited-contracts.log`, `mutations.log`, `mutations-transport-hardened.log`. The first focused mismatch and initial mutation survivor remain retained;the final oracle fixes are documented above.
- Final `mutations.py` SHA256: `5503f7c2612d5f0d011780e3d9d21574bb633d5486fe07d5804b53f9998d53c2` (an optional name filter was added for the fifth-only rerun;variant bodies unchanged). It compiles in-memory variants only;repository source is never rewritten. Each selected regression passes before and after restoration;the five distinct bad variants fail after hardening the fifth oracle. The deliberately omitted-cancellation mutant is rescued by the test's owned-writer/thread cleanup before return,not left running.
- Final code hashes: `scripts/check_desktop.py` = `25f50390cb5d9befcbb49804fedb46c806bd996b71a7062ea36a9a906d93d7c8`; `scripts/diagnose_wayland_publication.py` = `fb81dc61a8265469fc96a8060840d0d633fa0487a9948c46d85f7660736e9f6e`; `tests/test_wayland_publication.py` = `2acf8c9df8e793e84a96dd9cdf8198e0a773e9b54be44cdd0ce4a02e76602346`; inert fixture = `67201b334e61dd7afa9aca571216b713887a3a55cb21ecbe55a53c2cc1c61811`.
- Product binary unchanged before/after: `ebabec90bcf0311efc1b576fe7b16ca992ec755c9ea30ee16fb1578b929f4c96`. No build,new dependency,package,privilege,host input/clipboard/link,compositor change or unrelated process interaction.
- **Zero native launches.** Synthetic backend/frame tokens do not prove an actual backend,surface visibility,frame publication or response export. Actual GTK/AT-SPI/Wayland collector integration remains pending,as does the product cause;historical initiating error remains unknown. Latest required full host lifecycle6/4/0 remains failed;guard7/0/0 cannot compensate.
- Phase stays4/10,01-05 Task2WIP. Original3/3 and both1/1 diagnosis scopes stay consumed. Keyboard/default/Escape/focus/Orca/visual/overflow/quit-error-backstop remain separately unverified;no01-06 or phase completion.
- **Next decision only:** whether to coordinate and explicitly authorize a separate bounded native diagnostic using this locally verified observer. This repair grants no native run or automatic continuation.
