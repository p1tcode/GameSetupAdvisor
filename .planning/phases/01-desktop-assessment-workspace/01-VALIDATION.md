---
phase: "01"
slug: "desktop-assessment-workspace"
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-11-02"
---

# Phase 01 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.

Source: `01-RESEARCH.md`, especially Validation Architecture and Research Probes and Limits. The research recommendation is GTK4/libadwaita; dependency-policy compatibility must be resolved before adopting that graph. This document specifies future phase verification, not completed desktop acceptance.

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Existing Rust test harness on toolchain 1.99.1; proposed single-initialization native GTK integration harness plus standard-library Python lifecycle/install checks |
| **Config file** | `Cargo.toml`, `.cargo/config.toml`, `scripts/validate.py`, `.github/workflows/ci.yml`; desktop targets/display setup are implementation work |
| **Quick existing command** | `cargo test --locked --test cli_contract --test collection_contract --test report_contract --test history_contract` |
| **Expanded quick command after target creation** | `cargo test --locked --test workspace_contract --test cli_contract --test collection_contract --test report_contract --test history_contract` |
| **Full suite command** | `python3 scripts/validate.py`, after integrating native UI, worker and installed-application checks |
| **Native harness command after setup** | `GDK_BACKEND=x11 GTK_A11Y=test GSK_RENDERER=cairo xvfb-run -a dbus-run-session -- cargo test --locked --features desktop --test desktop_gui` |
| **Estimated runtime** | Measure after the initial desktop build; no stable desktop-suite duration was established by research |

The existing focused command passed 12 tests and `cargo test-all` passed 146 tests during research. The complete shared gate was not run in full during research. New workspace/native/desktop-worker/install targets do not exist yet.

## Sampling Rate

- **After each task commit:** Run the existing focused contracts and the relevant new workspace, widget or worker target once created. Keep checks matched to the changed behavior.
- **After each plan wave:** Run `cargo test-all` with a display available for native tests, an independent CLI-only build, and the applicable lifecycle/install checks.
- **Before `/gsd-verify-work`:** The expanded shared gate must pass, and the installed desktop workflow must have recorded human acceptance.
- **Quick-feedback target:** 60 seconds after compilation; measure actual duration and split slower lifecycle/native checks into explicit targeted commands if needed.
- Every automated command in a PLAN task must have an immediately following `<fails_when>` identifying its observable failure signal. Missing future targets must have an earlier creation dependency.

## Per-Task Verification Map

This is a requirement-level seed before PLAN files exist. The planner must replace the pending task/plan/wave cells with actual assignments and keep commands aligned with created targets and threat IDs. NEW targets are future implementation work, not runnable current checks.

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| Pending planner mapping | TBD | TBD | UI-01 | Pending threat mapping | Explicit Assess; separate installation identities; selection alone performs no collection | Reducer/service contract | `cargo test --locked --test workspace_contract` | NEW: `tests/workspace_contract.rs` | pending |
| Pending planner mapping | TBD | TBD | UI-01 | Pending threat mapping | Installed entry launches intended executable outside the checkout and preserves unrelated files | Native/staged installation | `python3 scripts/check_desktop_install.py` | NEW | pending |
| Pending planner mapping | TBD | TBD | UI-02 | Pending threat mapping | Readable groups/details; focus and labels; complete reachable coverage | Native widget integration | `GDK_BACKEND=x11 GTK_A11Y=test GSK_RENDERER=cairo xvfb-run -a dbus-run-session -- cargo test --locked --features desktop --test desktop_gui` | NEW: target and isolated display setup | pending |
| Pending planner mapping | TBD | TBD | UI-03 | Pending threat mapping | Loading/empty/partial/blocked/aborted/failed are distinct; prior results retain identity; Retry is explicit | Reducer and widget integration | `cargo test --locked --test workspace_contract`; native harness above | NEW | pending |
| Pending planner mapping | TBD | TBD | CORE-01 | Pending threat mapping | UI projection preserves the same captured conclusions, review status and evidence as CLI | Projection and existing contracts | `cargo test --locked --test workspace_contract --test cli_contract --test collection_contract --test report_contract --test history_contract` | Existing contracts plus NEW workspace target | pending |
| Pending planner mapping | TBD | TBD | SAFE-01 | Pending threat mapping | Desktop worker starts before GUI initialization and preserves guard admission, bounds and child cleanup | Real-process/lifecycle | `cargo test --locked --features desktop --test desktop_worker_contract`; `python3 scripts/check_desktop.py` | NEW | pending |
| Pending planner mapping | TBD | TBD | SAFE-01 | Pending threat mapping | Existing guard/worker regressions remain protected; no post-abort file opens | Existing unit/lifecycle | `cargo test --locked --lib guard::`; `cargo test --locked --lib inspection::worker::`; `python3 scripts/check_inspection.py`; `python3 scripts/check_collection.py` | Existing; scripts need fresh CLI binaries | pending |
| Pending planner mapping | TBD | TBD | SAFE-02 | Pending threat mapping | Private sentinels absent from display strings, tooltips, accessible properties and exported reports; evidence kinds preserved | Projection/widget privacy | `cargo test --locked --test workspace_contract`; native harness above | NEW UI assertions; existing CLI/report coverage retained | pending |

## Wave 0 Requirements

- [ ] Resolve the observed `target-lexicon` 0.13.5 `Apache-2.0 WITH LLVM-exception` policy incompatibility before dependency adoption; keep the dependency audit enabled and document any narrowly accepted policy change.
- [ ] Create toolkit-independent fake service, controlled clock/progress events and synthetic report/discovery factories.
- [ ] Create `tests/workspace_contract.rs`, a single-initialization `desktop_gui` native harness, and `tests/desktop_worker_contract.rs` with explicit Cargo targets as needed.
- [ ] Create `scripts/check_desktop.py` and `scripts/check_desktop_install.py` for synthetic lifecycle and isolated staged-install verification.
- [ ] Provision native build libraries, an isolated D-Bus session and Xvfb for headless native CI. Xvfb was unavailable on the research host; its live display is not a substitute for CI setup.
- [ ] Integrate the new checks with `scripts/validate.py` and CI while retaining independent CLI-only build/contract coverage.
- [ ] Replace this seed map's pending identifiers with actual plan tasks and phase-unique threat references.

## Required Behavior Coverage

- Empty versus failed/partial discovery; duplicate titles with distinct installation keys; disabled integrations; explicit selection versus assessment.
- Overview → setup group → finding → key facts → expanded evidence, preserved selection, scrolling and narrow/wide layouts.
- All actual report/guard outcomes, honest stage events, elapsed time, partial-result gaps, manual retry and earlier-report continuity after failure/abort.
- Equivalent captured data produces equivalent UI/CLI conclusions; separate live-run timing differences are not semantic failures. Draft advice remains distinct from published actions.
- Actual desktop worker supervision on synthetic PE data, with cleared display environment, empty PATH and unrelated working directory; preserve accepted evidence, resource limits and cleanup, including the installed binary.
- Window close/termination during active collection, child reaping and no subsequent guarded reads or action publication.
- Private synthetic sentinels in labels, tooltips, accessible properties, errors and exports; unchanged fixture content/modes/timestamps and no unexpected sidecars.
- GUI renderer initialization is not treated as evidence about a game's GPU, runtime selection or capabilities.
- Installation with spaces in user-local paths, valid desktop entry, checkout-independent launch, and uninstall preserving application registration/history data.

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Installed application-menu launch | UI-01 | Staged entry validation does not prove integration with the user's actual menu/session | Launch the installed app from the menu outside the checkout and confirm library-first startup and working assessment selection |
| Readable keyboard-driven report exploration | UI-02 | Widget assertions alone do not establish usability | Navigate library → Assess → group → finding → expanded evidence using keyboard; resize and scroll, checking focus, labels and context retention |
| System/Light/Dark on the target desktop | UI-02, D-09–D-11 | Real settings-service/theme behavior depends on the desktop/session | Exercise all three appearance modes and system preference changes; verify text, focus and finding states remain readable |
| Partial/new-attempt/previous-result clarity | UI-03 | Human interpretation of the result hierarchy needs direct review | Use synthetic scenarios to distinguish partial data, a blocked or aborted new attempt, and a labeled previous report |
| Wayland/X11 and accessibility claims | UI-01, UI-02 | Environment-specific acceptance cannot be inferred from headless success | Record which backends were exercised. Verify assistive-technology behavior on a suitable system before claiming it; Orca was unavailable during research |

Application tests use synthetic fixtures. Real-installation or real-launcher acceptance is recorded separately and is never inferred from a synthetic pass.

## Validation Sign-Off

- [ ] All tasks have `<automated>` verification or explicit earlier test-infrastructure dependencies
- [ ] Sampling continuity: no three consecutive tasks without automated verification
- [ ] Wave 0 covers every missing command/target
- [ ] No watch-mode flags or success-through-skip for mandatory checks
- [ ] Actual quick-feedback latency measured against the 60-second target
- [ ] Task map matches finalized plans and phase-unique threat IDs
- [ ] Installed native workflow acceptance recorded
- [ ] `nyquist_compliant: true` set only after the applicable validation audit

**Approval:** pending
