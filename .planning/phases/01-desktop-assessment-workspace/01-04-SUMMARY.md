---
phase: 01-desktop-assessment-workspace
plan: "04"
subsystem: desktop
tags: [rust, gtk4, library, identity, refresh, wayland, tdd]
requires:
  - phase: 01-03
    provides: Shared early worker dispatch and nonblocking real progress
provides:
  - Full-key library reducer wired to native ListView buttons and explicit Assess
  - Private production handles behind a construction-time public-DTO backend
  - Serialized busy rejection and generation-attributed safe discovery refresh
  - Retained unavailable reports and complete safe discovery coverage projection
affects: [01-05, 01-07, desktop-verification]
actuals:
  tokens: 55815
  tasks: 2
  commits: 15
plan_head_before: 704c180696a5c74179418762a816ca9e1846053d
plan_head_after: 4a25fb54b11aa8ca6651eb2977c6751dbfdcd31c
tech-stack:
  added: []
  patterns: [Full-key intents, private backend handles, bounded admission, immutable retained reports, native focus anchors]
key-files:
  created:
    - src/workspace/session.rs
    - src/workspace/jobs.rs
    - src/desktop/library_view.rs
    - tests/workspace_contract.rs
    - tests/support/workspace.rs
    - tests/test_workspace_contract.py
    - tests/test_desktop_driver.py
  modified:
    - src/workspace/mod.rs
    - src/desktop/mod.rs
    - scripts/check_desktop.py
    - docs/decisions.md
    - src/collection/mod.rs
    - src/collection/tests.rs
key-decisions:
  - "Keep full installation keys authoritative in reducer, service admission, native navigation and retained reports; never substitute titles or row positions."
  - "Retain prior discovery generation and private handles on failure; only successful rediscovery reconciles availability."
  - "Expose original typed gaps, safe source distinctions, integration policies/detection and support-tool counts without new collection or policy editing."
  - "Honor background/nonintrusive testing: coordinate remaining host-Wayland windows, never activate the host desktop to manufacture global focus evidence."
  - "Keep the observer-ordering unit oracle independent of live procfs through private construction only; public analysis always uses Guard::start."
  - "Discard incomplete AT-SPI snapshots within the original deadline; preserve real API errors and expose only bounded payload-free diagnostic locations."
requirements-completed: []
requirements-referenced: [UI-01, UI-03, SAFE-01, SAFE-02]
coverage:
  - id: library-state
    description: Independent safe identities, no autoselection, explicit assessment and pure focus/scroll anchors
    verification:
      - kind: integration
        ref: "cargo test --locked --test workspace_contract"
        status: pass
    human_judgment: false
  - id: refresh-service
    description: Exact-key reconciliation, retained reports, complete coverage and bounded service admission
    verification:
      - kind: integration
        ref: "tests/workspace_contract.rs#refresh_service_injection_serializes_rejects_busy_and_revalidates_exact_keys"
        status: pass
      - kind: integration
        ref: "tests/workspace_contract.rs#production_backend_retains_handles_on_failure_and_drops_them_only_on_success"
        status: pass
    human_judgment: false
  - id: native-final
    description: Final native library return, refresh and retained accepted PE evidence
    verification:
      - kind: automated_ui
        ref: "python3 scripts/check_desktop.py --suite tracer --backend x11"
        status: pass
      - kind: automated_ui
        ref: "nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host"
        status: pass
    human_judgment: false
  - id: shared-gate
    description: Existing core and compatibility gates
    verification:
      - kind: integration
        ref: "cargo test --locked --test cli_contract --test collection_contract --test report_contract --test history_contract"
        status: pass
      - kind: other
        ref: "nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/validate.py"
        status: pass
    human_judgment: false
  - id: native-driver-boundary
    description: Complete bounded AT-SPI sampling and payload-free failure diagnostics without weakening native assertions
    verification:
      - kind: unit
        ref: "/usr/bin/python3 -I -B -m unittest discover -s tests -p test_desktop_driver.py -v"
        status: pass
    human_judgment: false
duration: "23min recorded implementation; repair/closeout active time not measured"
started_at: "2026-11-03T18:26:15Z"
implementation_committed_at: "2026-11-03T18:49:13Z"
completed: 2026-11-04
status: complete
---

# Phase 01 Plan 04: Installation-Keyed Library, Selection and Safe Refresh Summary

**Native library navigation and serialized refresh preserve exact installation identity, safe coverage and retained reports, with the shared gate and repaired final host-Wayland default/strict tracer verified.**

## Status and Accounting

- **Plan 01-04 is complete: 2/2 tasks and both final verification blockers resolved.** The original halt in `f4fe609`/`fe897d9` was valid at the time; later repairs and actual final results below resolve it without redoing either task.
- The user selected **Run it now** for an explained two-window batch. The orchestrator's actual final **2026-11-04 host-Wayland** default/strict tracer passed after the service/refresh changes and scoped driver repair. This is new final native evidence, not the earlier task-1 Wayland pass or X11 substitution.
- Phase 01 is **4/10 plans complete**; next is **01-05**, dispatched separately. All six whole-phase requirements remain pending. No human appearance, keyboard/focus, Orca or menu acceptance is inferred from launch authorization or automated success.
- Recorded implementation episode: **22m 58s**, from execution initialization through the final task commit; initial mandatory reading and closeout excluded.
- Repair/debug sessions and human waits span later checkpoints; their combined active duration was not measured. The duration field is the recorded implementation episode, not an invented total.
- The original ledger `.git/gsd-plan-head-before-01-04` is unchanged at `704c180696a5c74179418762a816ca9e1846053d`. Actuals use a **fixed pre-closeout snapshot** ending at `4a25fb54b11aa8ca6651eb2977c6751dbfdcd31c`: `git rev-list --count <before>..<after>` measured **15**, including task, scoped repair, and intervening planning/pause/resume commits, not 15 task commits.
- `git diff --no-ext-diff --no-color <before> <after>` measured **223,259 characters**; canonical `estimateTokens = ceil(chars/4)` is **55,815**. The snapshot changes **23 paths: 13 product/test/documentation paths and 10 planning paths**. This metadata closeout is outside that fixed snapshot; later HEAD movement must not silently rebase the measurement.
- Original implementation-only accounting remains historical: base through `5966e1b7fa1be47fdb42f7ea90344f39d15ff239`, **4 measured commits**, **10 paths**, **110,934 diff characters / 27,734 tokens**. The expanded actuals above include the subsequent repairs and tracking, without overwriting the original ledger or disguising their cost.

## Accomplishments and Exported Interfaces

- `WorkspaceSession`, `DiscoveryState`, `SessionIntent`, `ViewAnchor`: pure discovery, selection, availability, generation and navigation state. `intent` emits an optional owned `JobRequest`; only explicit Assess can emit assessment. `apply` checks operation token/owner, and `fail_active` handles admission/disconnection failures through the same transition. Startup activates none, even for one installation.
- `DiscoveryView::project`: joins `GameSummary.instance` to actual instances, validates the full existing key and launcher/type combination, reuses the collector title filter, and sorts safe title/launcher/type/full key. No title/store-ID deduplication or abbreviated-key identity. All gaps retain ordinal/area/issue and known source distinctions; unknown labels have a visible safe fallback. Integration policy/detection and support-tool exclusion counts remain available with zero games. Invalid display identities are explicitly counted, not silently presented.
- `LibraryView`: real ListView + SingleSelection with autoselect disabled, SignalListItemFactory and visible clickable native buttons using `list.activate-item`. Plain wrapping identity text is shared by visible labels, tooltips and accessibility. Full-key anchors restore the actual button and scroll position on Library return. Rows/coverage scroll; no fixed maximum row height or essential ellipsis. Final all-state/480px/200% native adequacy still belongs to 01-07.
- `Backend: Send`, `ProductionBackend`, `WorkspaceService::with_backend`: trusted construction-time injection uses only public DiscoveryReport/AutomaticReport DTOs and real stage observers. Only jobs.rs owns production `Vec<Game>`. Default spawn uses existing production discovery and guarded collection, including manual path-only registrations. No public Host, alternate worker path, policy editor, stale-lock deletion, schema change or new dependency.
- Admission rejects busy requests until terminal drain. The request and reliable terminal channels each have capacity one; progress retains the proven independent try-lock coalescing. Both service availability and production handles revalidate the exact key. A foreign-key report is rejected. Collector root/membership checks and worker dispatch/env/limits remain unchanged.
- Refresh preserves prior rows/coverage until success, retains them with C07 on failure, and exposes the prior discovery generation. Initial failure uses C06, not empty success. Vanished/invalid targets retain session reports and show C26 with insensitive Assess until successful rediscovery. Retained unavailable reports remain reachable from Library. This is not persistent history or the later finalized-report/latest-attempt policy.
- GTK receives a reducer snapshot before native mutations, avoiding reentrant RefCell borrows from focus callbacks. Refresh does not move focus away from header/other-page controls. Normal user-initiated application launch behavior is unchanged.
- Scoped observer repair keeps public `analyze_with_observer` on `Guard::start`, with only the owning unit test using private construction-time control. Scoped driver repair discards incomplete AT-SPI traversals, retains the original deadline and real API failures, and emits bounded numeric source locations instead of exception payloads. These repairs do not introduce public guard injection or weaken native scenario assertions.

## Task Commits

| Task / gate | Commit | Result |
|---|---|---|
| 01-04-01 RED | `a049100` | Compiled identity/navigation/projection assertions fail as intended |
| 01-04-01 GREEN | `63d6922` | Native LibraryView and reducer; task contracts and host-Wayland default/strict tracer pass |
| 01-04-02 RED | `2fb6a98` | Retained report, exclusion accounting and injected backend assertions fail as intended |
| 01-04-02 GREEN | `5966e1b` | Safe refresh/service implementation; task contracts and separate X11 tracer pass; final gates were still open at this commit |
| Observer-entry repair | `3be21fd` | Private test-construction seam; causal boundary/reversion, ordering mutant, feature/stability checks and full default shared gate pass |
| Native-driver repair | `d2a7b4d` | Complete bounded sampling and safe diagnostics; 19 non-GUI contracts, eight mutants, 100 repetitions and isolated X11 3/3 pass; subsequent authorized final Wayland 2/2 pass |

Historical metadata commits: `f4fe609` (halted summary), `fe897d9` (tracking), `b1108d8` (testing preference/debug handoff), `642f2dd` (observer checkpoint), `5ef12f0` (pause), `6da0fa6` (exclude halted summary from completion), `bfac87e` (resume), `b22ead9` (consume saved handoff), `4a25fb5` (driver checkpoint). These explain the measured 15-commit range; they are not additional implementation tasks.

Normal hooks and supplied-root/protected-HEAD guards are retained. No branch/worktree change, push, stash/reset/clean, package installation or privilege escalation occurred in closeout. The debug records are intentionally moved to `.planning/debug/resolved/`; the consumed phase `.continue-here.md` is intentionally deleted only after complete summary/tracking are safely written. Its preferences remain in CONTEXT and DISCUSSION-LOG, and its history stays in git. No implementation, test or package file is changed by closeout.

## TDD Gate Compliance

Both RED records preserve actual compiled Rust output through the small standard-library unittest adapter; both received **RED_EVIDENCE_OK** before implementation:

- `target/01-04-01-RED.json`: three Rust tests executed. Startup emitted None instead of Discover; failure delivery was not applied; independent sorted projected keys were empty. These are intended assertions, not compile/import/setup/zero-test failures.
- `target/01-04-02-RED.json`: three refresh tests executed. Excluded-tool count was 0 instead of 2; construction-time injection returned Err; the completed report was absent. Existing basic row retention from task 1 was not falsely claimed as a new RED failure.

Each GREEN descends from its task's RED. All compile-only scaffolds were replaced. Final adapter runs pass (library and refresh filters). No separate refactor commit was necessary. Global TDD/MVP gates remained disabled as dispatched; task-level TDD was performed.

## Verification Actually Performed

The following records actual execution from the original tasks, scoped debugger sessions and orchestrator. Closeout checked artifacts, commit ancestry, scoped diffs and retained logs only; it did **not** rerun passing broad/native checks or open windows.

| Check | Actual result |
|---|---|
| `cargo test --locked --test workspace_contract` | PASS: 10 tests, no ignored/skipped cases |
| Public reducer cases | PASS: zero/one/equal-title keys; 96 long-label rows; exact suffixes; no autoactivation; focus/Library intents emit no requests; anchors; pending/empty/error; stale-token rejection; invalid/disappeared/rediscovered keys |
| Public coverage/service cases | PASS: zero/one/all 16 issue variants; original source/area/issue; all policies/detection states; exclusions without games; withheld private labels; 200 rejected busy requests; no queued jobs; foreign report rejection; retained generations/reports |
| Production-backend child contract | PASS: synthetic HOME/XDG/manual registration only; failed policy discovery retains handle; missing root emits CheckingInstallation then rejects before content; successful empty discovery removes handle |
| `cargo test --locked --lib workspace::` | PASS: 7 existing projection/progress/clock/handoff contracts after extraction; also passed in shared library run |
| Task-1 host-Wayland tracer | PASS: 2 exercised / 0 failed / 0 unavailable; actual GDK Wayland, accepted PE, no selection-triggered opens, unchanged fixtures |
| Original post-task Xvfb-X11 tracer | PASS: 3 exercised / 0 failed / 0 unavailable; two positives plus strict unavailable-Wayland rejection; added Library return, refresh generation, policy/exclusion and retained-evidence checks |
| Prior authorized final host-Wayland replay | **FAIL, historical:** both default/strict cases reported `GSA_TEST_FAILURE=AttributeError`; 2 exercised / 2 failed / 0 unavailable, 12.689s. Parent chain: `main.run_case` → `launch_case:262` → `require:39`; inner traceback was not retained |
| Repaired final host-Wayland tracer, 2026-11-04 | **PASS:** default/strict actual Wayland, 2 exercised / 0 failed / 0 unavailable, accepted PE and unchanged fixtures, 9.316s, exit 0; details below |
| Focused CLI/collection/report/history command | PASS: 12 tests, no schema/golden regeneration |
| Remaining core/inspection/PE/desktop-worker integration targets | PASS: 15 tests, including accepted three-binary descriptor-fed PE evidence |
| `cargo lint`, formatting, check-all, strict rustdoc | PASS |
| All-feature binaries and separate no-default-feature CLI build | PASS |
| Settings, PE fixture, unprivileged, inspection/collection lifecycle scripts | PASS: 18 setting scenarios, real positive workers, guarded cancellation/no later opens, immutable history and write-boundary checks; no host-visibility-only substitute |
| Root/fuzz dependency gates | PASS; existing system-deps duplication and unused fuzz exception warnings remain unchanged |
| Original `python3 scripts/validate.py` | **FAIL, historical:** default `cargo test-all` passed 135/136 library tests; unchanged observer-entry child test failed |
| Original exact focused observer-entry reproduction | PASS: 1/1; this was not a passing default shared gate |
| `nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/validate.py` after `3be21fd` repair | **PASS (all):** 136 library + 37 integration tests, remaining checks and both dependency gates; one justified default-concurrency run after causal verification |
| Observer causal/adjacent checks | PASS: control vs owned over-limit-argv reproduction; fixed/reapplied boundary matrices 5/5 versus original fixture 3/5; ordering mutant killed; focused all/no-default features; ten default-concurrency all-feature library runs, 1360 executions |
| `/usr/bin/python3 -I -B -m unittest discover -s tests -p test_desktop_driver.py -v` | PASS: 19 non-GUI contracts; incomplete samples never satisfy predicates, original deadline enforced, real API errors and privacy/ownership/size checks preserved |
| Driver causal/mutation/stability checks | PASS: exact pre-fix source replay reproduces `None.clear_cache`; fixed source passes; eight hand-seeded mutants killed, 100 repetitions / 1900 test executions pass |
| `nice -n 10 env CARGO_BUILD_JOBS=2 PYTHONDONTWRITEBYTECODE=1 python3 -B scripts/check_desktop.py --suite tracer --backend x11` after driver repair | PASS: 3 exercised / 0 failed / 0 unavailable in 18.679s; actual X11 positives, accepted PE/unchanged fixtures, strict unavailable-Wayland negative |
| Protected-surface review | Original tasks left collector/guard/worker/CLI/schema/goldens unchanged. Later `3be21fd` changes only collection entry delegation and its owning test; public guard policy stays unchanged. `d2a7b4d` changes only Python driver/tests; manifests/lockfiles and schemas remain unchanged |

Original post-task X11 binary SHA-256: `5967f59115840e16183951f4b0f38a77ac789043c2280e1f35fc6d15f5d7ea24`. Actual name/description reads (each): default fallback **5,472**, explicit X11 **5,399**; each positive had 275 nonempty descriptions. Original log: `target/01-04-x11.log`.

The task-1 host-Wayland binary was `977108c881b841ca626de464dab75394a360b1b5a1a03b2d0d75d3b5001a54af`, with **2,910** actual name/description reads per positive. That earlier result is deliberately not reported as proof of the final binary.

### Final Authorized Host-Wayland Result

Actual orchestrator command, run once after the user's **Run it now** response:

`nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host`

| Case | Requested / actual | Scope | Accepted PE | Unchanged fixture | Exercised / failed / unavailable | Names / descriptions read | Nonempty names / descriptions |
|---|---|---|---|---|---|---|---|
| test_default_wayland | wayland / wayland | host-wayland | true | true | 1 / 0 / 0 | 5465 / 5465 | 3754 / 275 |
| test_strict_wayland | wayland / wayland | host-wayland | true | true | 1 / 0 / 0 | 5453 / 5453 | 3735 / 275 |

Both cases **OK**; **2 tests in 9.316s**, **2 exercised / 0 failed / 0 unavailable**, **exit 0**; checkout clean afterward. Both actual binary SHA-256 values: `5c6ffcc898de26e69787d36f1c44f21aa14c7970ae1cc5d82dc546a9c6d122e8`. The same product executable had post-repair X11 reads of **5450** (fallback) and **5401** (explicit), each with 275 nonempty descriptions. No Rust change was made by the driver repair.

The orchestrator supplied this final actual result and accepted the closeout. The user was warned about two brief synthetic windows and possible compositor focus before authorizing the run. This consumed authorization is **not** a human visual/keyboard/Orca/menu review and does not authorize additional host windows. The closeout agent did not execute this command again.

### Historical Attribution Limits

- Observer test: a controlled unrelated process with over-limit argv reproduced `Some(MissingInsight)` versus the unit oracle's unconditional `Some(TargetRunning)`. Fixture reversion/reapplication establishes the non-hermetic test defect. The original child stderr was lost, so its precise historical environmental trigger is still unknown; churn experiments did not prove a race.
- Native driver: isolated real X11 traversal reproduced `observe:480` → `wait:359` → `snapshot:339`, absent child and `clear_cache`; synthetic replay confirmed the defect. The old host-Wayland batch retained only the exception class. The repaired final Wayland pass resolves acceptance but cannot reconstruct that old traceback or prove its exact trigger was identical.
- Durable causal experiments, commands and results are archived in `.planning/debug/resolved/observer-entry-shared-test.md` and `.planning/debug/resolved/wayland-tracer-attribute.md`. Retained shared-gate log: `/tmp/opencode/observer-entry-shared-test/shared-validation.log`. No passing broad gate was rerun for the Python-only repair or metadata closeout.

## Native Focus Investigation and New User Constraint

Before the user's steering, an additional, not originally required, AT-SPI global-FOCUSED assertion failed on Library return. One button-restoration repair attempt did not satisfy it. A bounded observation of only the owned fixture found the child alive, the expected focusable row present, **no globally focused node and no active toplevel**. GTK documentation distinguishes `is_focus` (logical toplevel focus) from `has_focus` (requires global input focus). This did **not** establish a product focus-restoration failure, contrary to the initial working hypothesis.

Removed that newly added invalid host-precondition assertion and temporary diagnostics. All original tracer assertions remain, plus actual return/refresh/retained-evidence assertions. Logical anchors are tested; global keyboard/focus/Orca usability is **not** claimed. The remaining native acceptance still belongs to its owning plans, not an inferred pass from row labels or X11.

**Continuing execution constraint:** the user moved this work to the background because repeated popups/focus changes disrupt other work, especially gaming. The original implementation executor launched no further host windows after that message; later host batches were separately authorized, including the final passing batch above. Diagnosis used non-GUI/isolated X11 only; closeout opened nothing. Do not intentionally activate/focus the host desktop, change compositor rules/settings/focus policy, interact with unrelated apps, install another compositor or introduce a production test bypass. Normal launch behavior stays intact. Future necessary host windows still need coordination; this run's authorization is consumed. Close/reap only owned synthetic processes promptly.

All native observations used fresh private dbus-daemon/AT-SPI sessions, bounded launched-PID traversal and synthetic HOME/XDG. No host clipboard, external URL, user accessibility bus or unrelated private application was accessed. The orchestrator preserved the user preference in CONTEXT and DISCUSSION-LOG; closeout does not alter those planner-owned contracts, UI-SPEC or VALIDATION.

## Deviations from Plan

1. **[Rule 3 — Blocking] RED report adapter.** Added `tests/test_workspace_contract.py` because the classifier lacks a Rust-console adapter. Actual target assertions and unmodified output are preserved; both RED and final GREEN evidence pass. Commit `a049100`.
2. **[Rule 2 — Verification/documentation] Supporting paths.** Updated the native driver and contributor-required decision log; task 2 also updates controller/session wiring required to actually consume extracted service/state rather than leave scaffolding. No later-plan feature or dependency was substituted. Commits `63d6922`, `5966e1b`.
3. **[Rule 3 — Verification precondition] Global focus versus logical focus.** Diagnosed and removed the extra invalid inactive-host assertion, retained the real button restoration and every original mandated tracer check, and explicitly left native focus acceptance unclaimed. Commit `5966e1b`. The user steering then deferred final visible verification rather than permitting more intrusive retries.

4. **[Rule 1 — Bug, separately authorized owner-scoped repair] Non-hermetic observer-entry unit oracle.** Found at final shared validation in previously unchanged code. The private construction-time factory separates observer ordering from live procfs visibility while the public API always supplies `Guard::start`; exact reason/stage/no-evidence assertions remain. Files: `src/collection/mod.rs`, `src/collection/tests.rs`. Causal reversion, boundary/order/feature/stability checks and the full default shared gate pass. Commit `3be21fd`, checkpoint `642f2dd`; accepted by orchestrator review. Original historical stderr is not invented.
5. **[Rule 1 — Bug] Nullable native-driver traversal and lost diagnostics.** Found during the final native checkpoint and reproduced under isolated X11. Discard whole incomplete snapshots within the original deadline, propagate real API/assertion errors, and emit only fixed kinds/numeric driver locations. Files: `scripts/check_desktop.py`, `tests/test_desktop_driver.py`. Nineteen contracts, eight mutants, 100 repetitions, isolated X11 and subsequently authorized actual final Wayland pass. Commit `d2a7b4d`, checkpoint `4a25fb5`; no Rust or native assertion changes in this repair.

WINDOWS entries 17–19 retain the resolved supporting deviations. Entry **21** was already fixed on resume after the shared-gate repair; entry **20** is fixed at closeout **only because actual final Wayland now passed**. Neither is waived. No authentication gate occurred.

## Issues Encountered and Remaining Acceptance

Both former plan-blocking verification items are resolved with the evidence above; `deferred-items.md` retains their history and resolution. No goal-blocking implementation stub, skipped test or unrun plan verification remains. Optional installed mutation tooling was unavailable during debugging; actual hand-seeded mutations were performed without installing packages. No unmodeled network, auth, file-access or schema trust boundary was introduced; public guard behavior and native ownership/privacy bounds remain intact.

Human appearance, keyboard/focus/Orca, installed-menu, adaptive all-state/overflow and remaining whole-phase safety/compatibility acceptance still belong to later owning plans (including 01-07/01-10). The UI-01 unclassified edge stays flagged in 01-02. These are not silently completed by this library/workspace slice.

## Next Phase Readiness

Ready for **01-05** as the next separate orchestrator dispatch: **4/10 phase plans complete**, current/next plan **5**. Do not start it in this metadata closeout. Keep **UI-01, UI-02, UI-03, CORE-01, SAFE-01 and SAFE-02 incomplete**; `requirements-completed` remains empty because shared phase-wide delivery/verification is unfinished. Other halted summaries must never count as completion. The consumed phase handoff is removed only after complete summary/tracking are safely written; HANDOFF.json was already consumed on resume.

## Self-Check: PASSED

- All seven created and six modified key paths exist. Original task, repair and checkpoint commits are ancestors of HEAD; the evaluation-scope resolver found the plan's commits on this branch.
- The unchanged persisted ledger and fixed `plan_head_after` reproduce **15 commits**, **223,259 diff characters** and **55,815 tokens**. Original four-commit implementation accounting remains separately preserved.
- SDK frontmatter extraction and the installed YAML parser accept `status: complete`, seven created/six modified key files, quoted command references, numeric actuals and empty completed requirements. All recorded automated coverage entries pass; later judgment-dependent acceptance is explicitly unclaimed.
- Both debug archives parse as resolved. WINDOWS 20 is fixed from the actual final Wayland pass; WINDOWS 21 remains fixed with its original resume-time resolution timestamp. Ledger has **0 open / 21 fixed / 0 waived** entries.
- Scoped source/test review and stub/skipped-test scan found no goal-blocking stub or skipped test. Closeout changes planning metadata only; intentional archive moves and consumed-handoff deletion are documented. No implementation/test validation was rerun and no host window was opened.
