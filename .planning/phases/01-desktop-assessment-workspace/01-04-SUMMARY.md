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
  tokens: 27734
  tasks: 2
  commits: 4
plan_head_before: 704c180696a5c74179418762a816ca9e1846053d
plan_head_after: 5966e1b7fa1be47fdb42f7ea90344f39d15ff239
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
  modified:
    - src/workspace/mod.rs
    - src/desktop/mod.rs
    - scripts/check_desktop.py
    - docs/decisions.md
key-decisions:
  - "Keep full installation keys authoritative in reducer, service admission, native navigation and retained reports; never substitute titles or row positions."
  - "Retain prior discovery generation and private handles on failure; only successful rediscovery reconciles availability."
  - "Expose original typed gaps, safe source distinctions, integration policies/detection and support-tool counts without new collection or policy editing."
  - "Honor background/nonintrusive testing: coordinate remaining host-Wayland windows, never activate the host desktop to manufacture global focus evidence."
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
        ref: "python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host"
        status: unknown
    human_judgment: true
    rationale: Final host-Wayland replay is deferred for a user-coordinated nonintrusive testing window; earlier task-1 Wayland and final X11 do not substitute.
  - id: shared-gate
    description: Existing core and compatibility gates
    verification:
      - kind: integration
        ref: "cargo test --locked --test cli_contract --test collection_contract --test report_contract --test history_contract"
        status: pass
      - kind: other
        ref: "python3 scripts/validate.py"
        status: fail
    human_judgment: true
    rationale: Default shared gate failed in an unchanged observer-entry test; focused reproduction passed but the cause and default gate remain unresolved.
duration: 23min
started_at: "2026-11-03T18:26:15Z"
implementation_committed_at: "2026-11-03T18:49:13Z"
completed: null
status: halted
---

# Phase 01 Plan 04: Installation-Keyed Library, Selection and Safe Refresh Summary

**Native library navigation and serialized refresh now preserve exact installation identity, safe coverage and retained reports; final host-Wayland replay and the default shared gate remain open.**

## Status and Accounting

- **Both task implementations and their named task contracts are committed. Plan acceptance is HALTED**, not complete. Do not count this summary as plan completion or start dependent expansion.
- Task 1's specified host-Wayland tracer passed after LibraryView extraction. Subsequent service/refresh changes have final X11 evidence, but not a final host-Wayland pass. All six whole-phase requirements remain pending.
- Recorded implementation episode: **22m 58s**, from execution initialization through the final task commit; initial mandatory reading and closeout excluded.
- **10 product/test/documentation paths** changed. The persisted `.git/gsd-plan-head-before-01-04` gives the measured base above. `git rev-list --count <before>..<after>` is **4**.
- `git diff --no-ext-diff --no-color <before> <after>` is **110,934 characters**; canonical `estimateTokens` is `ceil(chars/4)` = **27,734**, not harness usage. Planning closeout is outside this explicit snapshot.

## Accomplishments and Exported Interfaces

- `WorkspaceSession`, `DiscoveryState`, `SessionIntent`, `ViewAnchor`: pure discovery, selection, availability, generation and navigation state. `intent` emits an optional owned `JobRequest`; only explicit Assess can emit assessment. `apply` checks operation token/owner, and `fail_active` handles admission/disconnection failures through the same transition. Startup activates none, even for one installation.
- `DiscoveryView::project`: joins `GameSummary.instance` to actual instances, validates the full existing key and launcher/type combination, reuses the collector title filter, and sorts safe title/launcher/type/full key. No title/store-ID deduplication or abbreviated-key identity. All gaps retain ordinal/area/issue and known source distinctions; unknown labels have a visible safe fallback. Integration policy/detection and support-tool exclusion counts remain available with zero games. Invalid display identities are explicitly counted, not silently presented.
- `LibraryView`: real ListView + SingleSelection with autoselect disabled, SignalListItemFactory and visible clickable native buttons using `list.activate-item`. Plain wrapping identity text is shared by visible labels, tooltips and accessibility. Full-key anchors restore the actual button and scroll position on Library return. Rows/coverage scroll; no fixed maximum row height or essential ellipsis. Final all-state/480px/200% native adequacy still belongs to 01-07.
- `Backend: Send`, `ProductionBackend`, `WorkspaceService::with_backend`: trusted construction-time injection uses only public DiscoveryReport/AutomaticReport DTOs and real stage observers. Only jobs.rs owns production `Vec<Game>`. Default spawn uses existing production discovery and guarded collection, including manual path-only registrations. No public Host, alternate worker path, policy editor, stale-lock deletion, schema change or new dependency.
- Admission rejects busy requests until terminal drain. The request and reliable terminal channels each have capacity one; progress retains the proven independent try-lock coalescing. Both service availability and production handles revalidate the exact key. A foreign-key report is rejected. Collector root/membership checks and worker dispatch/env/limits remain unchanged.
- Refresh preserves prior rows/coverage until success, retains them with C07 on failure, and exposes the prior discovery generation. Initial failure uses C06, not empty success. Vanished/invalid targets retain session reports and show C26 with insensitive Assess until successful rediscovery. Retained unavailable reports remain reachable from Library. This is not persistent history or the later finalized-report/latest-attempt policy.
- GTK receives a reducer snapshot before native mutations, avoiding reentrant RefCell borrows from focus callbacks. Refresh does not move focus away from header/other-page controls. Normal user-initiated application launch behavior is unchanged.

## Task Commits

| Task / gate | Commit | Result |
|---|---|---|
| 01-04-01 RED | `a049100` | Compiled identity/navigation/projection assertions fail as intended |
| 01-04-01 GREEN | `63d6922` | Native LibraryView and reducer; task contracts and host-Wayland default/strict tracer pass |
| 01-04-02 RED | `2fb6a98` | Retained report, exclusion accounting and injected backend assertions fail as intended |
| 01-04-02 GREEN | `5966e1b` | Safe refresh/service implementation; task contracts and final separate X11 tracer pass; final plan gates remain open |

Normal hooks and supplied-root/protected-HEAD guards ran before commits. No branch/worktree change, push, stash/reset/clean, package installation, privilege escalation or tracked deletion. No product WIP remains; this halted summary preserves the committed implementation for continuation.

## TDD Gate Compliance

Both RED records preserve actual compiled Rust output through the small standard-library unittest adapter; both received **RED_EVIDENCE_OK** before implementation:

- `target/01-04-01-RED.json`: three Rust tests executed. Startup emitted None instead of Discover; failure delivery was not applied; independent sorted projected keys were empty. These are intended assertions, not compile/import/setup/zero-test failures.
- `target/01-04-02-RED.json`: three refresh tests executed. Excluded-tool count was 0 instead of 2; construction-time injection returned Err; the completed report was absent. Existing basic row retention from task 1 was not falsely claimed as a new RED failure.

Each GREEN descends from its task's RED. All compile-only scaffolds were replaced. Final adapter runs pass (library and refresh filters). No separate refactor commit was necessary. Global TDD/MVP gates remained disabled as dispatched; task-level TDD was performed.

## Verification Actually Performed

| Check | Actual result |
|---|---|
| `cargo test --locked --test workspace_contract` | PASS: 10 tests, no ignored/skipped cases |
| Public reducer cases | PASS: zero/one/equal-title keys; 96 long-label rows; exact suffixes; no autoactivation; focus/Library intents emit no requests; anchors; pending/empty/error; stale-token rejection; invalid/disappeared/rediscovered keys |
| Public coverage/service cases | PASS: zero/one/all 16 issue variants; original source/area/issue; all policies/detection states; exclusions without games; withheld private labels; 200 rejected busy requests; no queued jobs; foreign report rejection; retained generations/reports |
| Production-backend child contract | PASS: synthetic HOME/XDG/manual registration only; failed policy discovery retains handle; missing root emits CheckingInstallation then rejects before content; successful empty discovery removes handle |
| `cargo test --locked --lib workspace::` | PASS: 7 existing projection/progress/clock/handoff contracts after extraction; also passed in shared library run |
| Task-1 host-Wayland tracer | PASS: 2 exercised / 0 failed / 0 unavailable; actual GDK Wayland, accepted PE, no selection-triggered opens, unchanged fixtures |
| Final Xvfb-X11 tracer | PASS: 3 exercised / 0 failed / 0 unavailable; two positives plus strict unavailable-Wayland rejection; added Library return, refresh generation, policy/exclusion and retained-evidence checks |
| Final host-Wayland tracer | **DEFERRED** after user background/nonintrusion steering; exact command below |
| Focused CLI/collection/report/history command | PASS: 12 tests, no schema/golden regeneration |
| Remaining core/inspection/PE/desktop-worker integration targets | PASS: 15 tests, including accepted three-binary descriptor-fed PE evidence |
| `cargo lint`, formatting, check-all, strict rustdoc | PASS |
| All-feature binaries and separate no-default-feature CLI build | PASS |
| Settings, PE fixture, unprivileged, inspection/collection lifecycle scripts | PASS: 18 setting scenarios, real positive workers, guarded cancellation/no later opens, immutable history and write-boundary checks; no host-visibility-only substitute |
| Root/fuzz dependency gates | PASS; existing system-deps duplication and unused fuzz exception warnings remain unchanged |
| `python3 scripts/validate.py` | **FAIL** at default `cargo test-all`: 135/136 library tests passed; unchanged observer-entry child test failed |
| Exact focused observer-entry reproduction | PASS: 1/1; not a passing default shared gate |
| Protected-surface diff | Collector, guard, worker, CLI, manifests/lockfiles/policy, schemas and existing goldens unchanged |

Final X11 binary SHA-256: `5967f59115840e16183951f4b0f38a77ac789043c2280e1f35fc6d15f5d7ea24`. Actual name/description reads (each): default fallback **5,472**, explicit X11 **5,399**; each positive had 275 nonempty descriptions. Final log: `target/01-04-x11.log`.

The task-1 host-Wayland binary was `977108c881b841ca626de464dab75394a360b1b5a1a03b2d0d75d3b5001a54af`, with **2,910** actual name/description reads per positive. That earlier result is deliberately not reported as proof of the final binary.

## Native Focus Investigation and New User Constraint

Before the user's steering, an additional, not originally required, AT-SPI global-FOCUSED assertion failed on Library return. One button-restoration repair attempt did not satisfy it. A bounded observation of only the owned fixture found the child alive, the expected focusable row present, **no globally focused node and no active toplevel**. GTK documentation distinguishes `is_focus` (logical toplevel focus) from `has_focus` (requires global input focus). This did **not** establish a product focus-restoration failure, contrary to the initial working hypothesis.

Removed that newly added invalid host-precondition assertion and temporary diagnostics. All original tracer assertions remain, plus actual return/refresh/retained-evidence assertions. Logical anchors are tested; global keyboard/focus/Orca usability is **not** claimed. The remaining native acceptance still belongs to its owning plans, not an inferred pass from row labels or X11.

**Binding handoff constraint:** the user moved this work to the background because repeated popups/focus changes disrupt other work, especially gaming. After that message, no host-native window was launched. Only isolated Xvfb and non-GUI checks continued. Do not intentionally activate/focus the host desktop for observers or routine test updates; do not change compositor rules/settings/focus policy, interact with unrelated apps, install another compositor or introduce a production test bypass. Normal launch behavior stays intact. New Wayland windows may still receive compositor focus, so coordinate a short testing window through the orchestrator before the final replay. Close/reap only owned synthetic processes promptly.

All native observations used fresh private dbus-daemon/AT-SPI sessions, bounded launched-PID traversal and synthetic HOME/XDG. No host clipboard, external URL, user accessibility bus or unrelated private application was accessed. No planner-owned CONTEXT/UI-SPEC/VALIDATION artifact was changed.

## Deviations from Plan

1. **[Rule 3 — Blocking] RED report adapter.** Added `tests/test_workspace_contract.py` because the classifier lacks a Rust-console adapter. Actual target assertions and unmodified output are preserved; both RED and final GREEN evidence pass. Commit `a049100`.
2. **[Rule 2 — Verification/documentation] Supporting paths.** Updated the native driver and contributor-required decision log; task 2 also updates controller/session wiring required to actually consume extracted service/state rather than leave scaffolding. No later-plan feature or dependency was substituted. Commits `63d6922`, `5966e1b`.
3. **[Rule 3 — Verification precondition] Global focus versus logical focus.** Diagnosed and removed the extra invalid inactive-host assertion, retained the real button restoration and every original mandated tracer check, and explicitly left native focus acceptance unclaimed. Commit `5966e1b`. The user steering then deferred final visible verification rather than permitting more intrusive retries.

WINDOWS entries 17–19 record the resolved supporting deviations; entries **20–21 remain open**. No authentication gate occurred.

## Deferred Issues / Continuation Gate

1. **Coordinate the final host-Wayland run**, then execute once as a batched default/strict test:
   `python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host`
   Require actual Wayland and accepted PE evidence for both positives, no selection/refresh content opens, original privacy/fingerprint checks and final Library/refresh/retained-report assertions. Do not substitute X11 or restart visible diagnostics without coordinating.
2. **Investigate the unchanged shared-test failure in its owning scope.** `target/01-04-validation.log` reports `collection::tests::public_observer_entry_boundaries_use_only_isolated_fixture_environment` failed at `src/collection/tests.rs:1883`; its parent logs only child stdout. The exact focused all-features run passes. Cause is unestablished; concurrency is a hypothesis, not a diagnosis. No unrelated collector repair or repeated broad rerun was attempted. Independently executed remaining gate components all passed. A justified successful default `python3 scripts/validate.py` is still needed.

Details also live in `deferred-items.md`. No goal-blocking implementation stub or skipped test remains, and no additional unmodeled security surface was introduced. These verification limitations are explicit blockers, not Known Stubs disguised as completion.

## Next Phase Readiness

Do not advance beyond plan 01-04 yet. Keep this summary `status: halted`, phase completion at **3/10**, plan pointer at **4**, and all UI-01/UI-02/UI-03/CORE-01/SAFE-01/SAFE-02 boxes pending. `requirements.ready-ids` returned no ready IDs; no requirement-completion mutation was performed. After both gates are resolved, update this summary and state truthfully without redoing the four task commits.

## Self-Check: PASSED

- Artifact/claim self-check only: **plan acceptance remains halted** for the two gates above.
- All six created product/test paths and this summary exist; all four task commits are ancestors of HEAD. The persisted ledger, measured four commits and canonical diff-token calculation match frontmatter.
- Both the SDK frontmatter reader and installed YAML parser accept the file, including parsed `status: halted`, six created/four modified key files, nested coverage objects and no completed requirements. SDK numeric strings were explicitly converted for the ledger comparison; actual YAML numbers are numeric.
- No goal-blocking implementation stub, skipped Rust test or unexpected deletion was found. Protected collector/worker/schema/golden surfaces remain unchanged. WINDOWS entries 20–21 remain open rather than being waived or called passed.
