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
| **Framework** | Existing Rust test harness on toolchain 1.99.1; planned single-initialization GTK harness, standard-library installer checks and distro Python GI/Atspi actual-process driver (01-02, 01-07, 01-08) |
| **Config file** | `Cargo.toml`, `.cargo/config.toml`, `scripts/validate.py`, `.github/workflows/ci.yml`; desktop targets/display setup are implementation work |
| **Quick existing command** | `cargo test --locked --test cli_contract --test collection_contract --test report_contract --test history_contract` |
| **Expanded quick command after target creation** | `cargo test --locked --test workspace_contract --test cli_contract --test collection_contract --test report_contract --test history_contract` |
| **Full suite command** | `python3 scripts/validate.py`, after integrating native UI, worker and installed-application checks |
| **Native harness command after setup** | `GDK_BACKEND=x11 GTK_A11Y=test GSK_RENDERER=cairo xvfb-run -a dbus-run-session -- cargo test --locked --features desktop --test desktop_gui`; safe widget getters and supported accessibility roles/presence only, not exposed name/description values |
| **Exposed accessibility value command after 01-09-01** | `python3 scripts/check_desktop.py --suite a11y-privacy`; owns private Xvfb/D-Bus/AT-SPI setup, resolves the desktop_gui executable and drives its synthetic --a11y-scenario modes with GTK_A11Y=atspi |
| **Actual desktop process command after 01-02** | `python3 scripts/check_desktop.py --suite tracer`; requires a real native/AT-SPI session and positive host visibility, not the GTK test accessibility backend |
| **Lifecycle commands after 01-05** | `python3 scripts/check_desktop.py --suite lifecycle`; `python3 scripts/check_desktop.py --suite guard` |
| **Installed command after 01-08** | `python3 scripts/check_desktop_install.py --suite all` |
| **Estimated runtime** | Measure after the initial desktop build; no stable desktop-suite duration was established by research |

The existing focused command passed 12 tests and `cargo test-all` passed 146 tests during research. The complete shared gate was not run in full during research. New workspace/native/desktop-worker/install targets do not exist yet.

### Accessibility privacy observation boundary (planned)

- **Creation and wiring:** 01-07-01 creates the feature-required harness and test-only A11yPrivacyScenario modes `library`, `report`, `retry`, `failure`, `observer-control` in `tests/desktop_gui.rs`, using the existing planned `tests/support/workspace.rs` factories and construction-time fake backend. 01-09-01 extends the driver authored by 01-02 with `--suite a11y-privacy` before integrating it into the code/all gates; 01-09-02 strengthens the same regression matrix. No fixture, driver implementation or passing result is claimed to exist now. The interactive `--review-scenario` mode remains separate and grants no automatic or human acceptance verdict.
- **Executable:** The suite runs `cargo test --locked --features desktop --test desktop_gui --no-run --message-format=json`, selects the unique desktop_gui compiler-artifact executable and launches it directly with `--a11y-scenario NAME`. It observes that child's PID, not Cargo or the installed production binary. All inputs are invented synthetic reports/identities; no production collector or real installation is used.
- **Separate environments:** Preflight approved GTK/Adwaita, Xvfb/xauth, dbus-run-session, at-spi2-core bus/registry and a resolved distro Python interpreter with GI Atspi 2.0. The script runs its internal observer under a newly owned Xvfb and D-Bus session with synthetic HOME/XDG directories and private mode-0700 XDG_RUNTIME_DIR, removes inherited accessibility/session-bus and Wayland/NO_AT_BRIDGE settings, and sets child-local GTK_A11Y=atspi, GDK_BACKEND=x11, GSK_RENDERER=cairo and GSETTINGS_BACKEND=memory. Activate accessibility only on that new bus; never inspect or fall back to the user's bus/display. GTK_A11Y=test is confined to the independent in-process harness command. No Rust unsafe/FFI, threaded environment mutation, desktop settings change or automatic package installation is permitted.
- **Actual values, not proxies:** Through supported `gi.repository.Atspi` APIs, match the launched PID first, then read `Accessible.get_name()` and `Accessible.get_description()` for every reachable node at each named scenario state. Refuse unowned application roots without inspecting their content. Drive rows, every detail/disclosure, retained/previous outcomes, errors and relevant popovers/dialogs through native actions, realizing all fixture rows; refresh cached data on transitions. Require observed nodes/nonempty names per scenario, successful name and description reads, permitted Unicode title/full-key matches, and nonempty exact C01 Assess/C02 Retry descriptions at their applicable states. Inspect these returned strings for the private marker/sentinel variants. DTO inspection, property presence and harness stdout do not increment observed-value counts or discharge this gate.
- **Non-vacuous failure contract:** Report all four application scenarios and their observation points, exercised/failed/unavailable counts, nodes, name/description reads, nonempty values and exact matches. The standalone observer-control fixture must cause the same scanner to detect both deliberate name and description leaks; a timeout/registration error is not that expected rejection. Exit nonzero for any unexpected sentinel, missing scenario/state/positive match, zero required reads, wrong PID/session, API exception, exhausted traversal/deadline, missing prerequisite or failed control. Use bounded traversal/subprocess deadlines and finally cleanup; never silently truncate/skip. Both PLAN task 01-09-01 and 01-09-02 invoke the standalone suite, and `python3 scripts/validate.py --group code` / `python3 scripts/validate.py` must invoke it too.

Synthetic AT-SPI value observations establish exposed-value privacy only. Actual installed menu, Wayland/X11, keyboard interpretation and Orca/screen-reader acceptance remain the evidence-backed 01-10 checkpoint, with all four backstops unchanged.

## Sampling Rate

- **After each task commit:** Run the existing focused contracts and the relevant new workspace, widget or worker target once created. Once 01-09-01 creates the observer, include a11y-privacy for changes to synthetic accessibility fixtures or exposed names/descriptions. Keep checks matched to the changed behavior.
- **After each plan wave:** Run `cargo test-all` with a display available for native tests, an independent CLI-only build, and the applicable lifecycle/install checks.
- **Before `/gsd-verify-work`:** The expanded shared gate must pass, and the installed desktop workflow must have recorded human acceptance.
- **Quick-feedback target:** 60 seconds after compilation; measure actual duration and split slower lifecycle/native checks into explicit targeted commands if needed.
- Every automated command in a PLAN task must have an immediately following `<fails_when>` identifying its observable failure signal. Missing future targets must have an earlier creation dependency.

## Per-Task Verification Map

These are the actual planning assignments. Every row remains pending execution. NEW targets must be created by the named task before its verification; TDD tasks author their failing test/driver first. The only same-wave pair is 01-07/01-08, with disjoint modified files and isolated installation roots. Every runnable PLAN automated command has an immediately following fails_when sibling.

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 01-01-01 | 01-01 | 1 | UI-01, CORE-01, SAFE-01 | T-01-01, T-01-SC | Audit exact licensing/native boundary without dependency adoption | Read-only metadata + evidence review | `cargo metadata --locked --no-deps --format-version 1` | Existing command; NEW decision packet | pending |
| 01-01-02 | 01-01 | 1 | UI-01, CORE-01, SAFE-01 | T-01-01, T-01-SC | Blocking authorized approval, never implied by UI approval | Human gate + metadata check | `cargo metadata --locked --no-deps --format-version 1`; explicit authorized disposition required | Existing command; human decision pending | pending |
| 01-02-01 | 01-02 | 2 | UI-01, UI-03, SAFE-01, SAFE-02 | T-01-02, T-01-03, T-01-04, T-01-SC | Actual desktop → guarded PE worker → safe Partial report | Real-process tracer + policy | `python3 scripts/check_desktop.py --suite tracer`; `python3 scripts/validate.py --group dependencies` | NEW driver/desktop target created first in task | pending |
| 01-02-02 | 01-02 | 2 | UI-02, CORE-01, SAFE-02 | T-01-03, T-01-04 | Five groups, safe DTOs and unchanged CLI/schema/history | Inline/pure + actual process + existing contracts | `cargo test --locked --lib workspace::`; tracer; quick existing command above | NEW workspace tests in task; driver from 01-02-01 | pending |
| 01-03-01 | 01-03 | 3 | CORE-01, SAFE-01 | T-01-05 | All three entries dispatch before GTK/Clap, accept valid descriptor evidence | Executable/worker contracts | `cargo test --locked --features desktop --test desktop_worker_contract --test cli_contract`; `cargo test --locked --lib inspection::worker::` | NEW worker target created first in task; existing subsystem tests | pending |
| 01-03-02 | 01-03 | 3 | UI-03, CORE-01, SAFE-01 | T-01-06, T-01-07 | Actual nonblocking stages, no preflight collection claim, unchanged admission | Internal observer/guard + tracer | `cargo test --locked --lib collection::`; `cargo test --locked --lib guard::`; tracer | Existing tests extended; driver from 01-02 | pending |
| 01-04-01 | 01-04 | 4 | UI-01, UI-03, SAFE-02 | T-01-08, T-01-10 | Full-key unified library, no collection on selection | Reducer + actual native tracer | `cargo test --locked --test workspace_contract`; tracer | NEW contract target created first in task | pending |
| 01-04-02 | 01-04 | 4 | UI-01, UI-03, SAFE-01, SAFE-02 | T-01-08, T-01-09, T-01-10 | Refresh preserves rows/gaps; unavailable keys reject; one job | Service/reducer + existing contracts | `cargo test --locked --test workspace_contract`; quick existing command above | Target from 01-04-01; NEW shared fake factories | pending |
| 01-05-01 | 01-05 | 5 | UI-01, UI-03, SAFE-01, SAFE-02 | T-01-11, T-01-12, T-01-14 | Independent statuses, immutable owner/token, previous report and explicit Retry | Reducer + native tracer | `cargo test --locked --test workspace_contract`; tracer | Targets from 01-02/04 | pending |
| 01-05-02 | 01-05 | 5 | UI-03, SAFE-01, SAFE-02 | T-01-13, T-01-14 | Keep/quit lifecycle, no lingering worker or post-abort admissions | Actual-process lifecycle/guard + worker | `python3 scripts/check_desktop.py --suite lifecycle`; `python3 scripts/check_desktop.py --suite guard`; `cargo test --locked --features desktop --test desktop_worker_contract` | NEW suites added before verification; targets from 01-02/03 | pending |
| 01-06-01 | 01-06 | 6 | UI-02, UI-03, CORE-01, SAFE-02 | T-01-15, T-01-16, T-01-18 | Every finding/gap projected once, missing/unknown/provenance retained | Same-capture projection + existing schemas/history | `cargo test --locked --test workspace_contract --test collection_contract --test report_contract --test history_contract`; tracer | Existing targets from preceding plans/baseline | pending |
| 01-06-02 | 01-06 | 6 | UI-02, CORE-01, SAFE-02 | T-01-15, T-01-16, T-01-17 | Exact explanations, safe citations, progressive adaptive detail | Projection contracts + native build | `cargo test --locked --test workspace_contract`; `cargo check --locked --features desktop --bin gsadvisor-desktop` | Existing targets from 01-02/04 | pending |
| 01-07-01 | 01-07 | 7 | UI-01, UI-02, UI-03, SAFE-02 | T-01-19, T-01-20, T-01-21 | Native keyboard/focus/overflow at three sizes and 200% text; construct synthetic observer fixtures without claiming exposed-value checks | Single-initialization safe widget harness + scenario host | Native harness command above; `cargo test --locked --test workspace_contract` | NEW desktop_gui target and --a11y-scenario modes created first in task; external value reader owned by 01-09-01 | pending |
| 01-07-02 | 01-07 | 7 | UI-02, SAFE-02 | T-01-19, T-01-20, T-01-21 | Honest System/Light/Dark/high contrast, state/focus preserved | Native appearance + CLI-only build | Native harness command above; `cargo build --locked --no-default-features --bin gamesetupadvisor --bin gsadvisor` | Harness from 01-07-01 | pending |
| 01-08-01 | 01-08 | 7 | UI-01, CORE-01, SAFE-01, SAFE-02 | T-01-22, T-01-23 | Owned install/uninstall, Exec escaping and preserved runtime records | Staged installation | `python3 scripts/check_desktop_install.py --suite staged` | NEW installer/checker created first in task | pending |
| 01-08-02 | 01-08 | 7 | UI-01, CORE-01, SAFE-01, SAFE-02 | T-01-22, T-01-23, T-01-24 | Installed positive worker path, both CLIs and checkout independence | Installed real-process + preservation | `python3 scripts/check_desktop_install.py --suite worker`; staged suite | NEW worker suite added first; driver from 01-02 | pending |
| 01-09-01 | 01-09 | 8 | UI-01, UI-02, UI-03, CORE-01, SAFE-01, SAFE-02 | T-01-25, T-01-27, T-01-SC | Non-skipping CLI/native/installed gates, isolated actual accessibility value reads and Ubuntu runtime floor | External GI/AT-SPI privacy + full code/dependency gates | `python3 scripts/check_desktop.py --suite a11y-privacy`; `python3 scripts/validate.py --group code`; `python3 scripts/validate.py --group dependencies` | Existing validator/CI extended; driver from 01-02 and fixture host from 01-07; NEW a11y-privacy suite created before invoking/integrating it | pending |
| 01-09-02 | 01-09 | 8 | CORE-01, SAFE-01, SAFE-02 | T-01-26, T-01-27 | Same captured semantics, safe native/export values, externally observed accessible names/descriptions and unchanged history | Parity/privacy/widget + external AT-SPI + full gate | Expanded quick command above; native harness; `python3 scripts/check_desktop.py --suite a11y-privacy`; `python3 scripts/validate.py` | Targets extended; external value observer exists only after 01-09-01 | pending |
| 01-10-01 | 01-10 | 9 | UI-01, UI-02, UI-03, CORE-01, SAFE-01, SAFE-02 | T-01-28, T-01-29 | Honest evidence packet, no invented native/review claims | Full installed/gate evidence preparation | `python3 scripts/check_desktop_install.py --suite all`; `python3 scripts/validate.py` | Targets from 01-08/09; NEW acceptance record | pending |
| 01-10-02 | 01-10 | 9 | UI-01, UI-02, UI-03, CORE-01, SAFE-01, SAFE-02 | T-01-28, T-01-29 | Actual menu/keyboard/appearance/AT review; backstops abstain without evidence | Native-human checkpoint | Native harness command above plus direct recorded human observations | Automated target exists only after 01-07; native evidence pending | pending |

## Wave 0 Requirements

- [ ] 01-01-02 → 01-02-01: Resolve the observed `target-lexicon` 0.13.5 `Apache-2.0 WITH LLVM-exception`/native-library policy decision before dependency adoption; retain both dependency audits.
- [ ] 01-04-01/02: Create the toolkit-independent reducer contracts, fake service, controlled clock/progress and synthetic report/discovery factories before their test invocations.
- [ ] 01-03-01, 01-04-01, 01-07-01: Create `desktop_worker_contract`, `workspace_contract` and feature-required single-initialization `desktop_gui` respectively before consumption.
- [ ] 01-07-01 → 01-09-01: Create synthetic --a11y-scenario modes first, then implement the external a11y-privacy suite with actual name/description reads, positive expected-value matches and deliberate leak controls before adding/running its shared-gate invocation.
- [ ] 01-02-01, 01-05-02, 01-08-01/02: Create actual-process tracer, guard/lifecycle suites and staged/installed checker before their verification commands.
- [ ] 01-02/07/09 preconditions and 01-09-01 CI: Provision native libraries, isolated D-Bus/Xvfb, accessibility bus/registry and distro Python GI/Atspi; missing mandatory tools fail clearly. Research-host live display does not replace CI provisioning or authorize using the user's accessibility bus for synthetic checks.
- [ ] 01-09-01: Integrate new checks while retaining independent CLI-only coverage and both dependency graphs.
- Planning identifiers are now assigned above; no implementation, environment provisioning or Nyquist audit completion is inferred from that mapping.

## Required Behavior Coverage

- Empty versus failed/partial discovery; duplicate titles with distinct installation keys; disabled integrations; explicit selection versus assessment.
- Overview → setup group → finding → key facts → expanded evidence, preserved selection, scrolling and narrow/wide layouts.
- All actual report/guard outcomes, honest stage events, elapsed time, partial-result gaps, manual retry and earlier-report continuity after failure/abort.
- Equivalent captured data produces equivalent UI/CLI conclusions; separate live-run timing differences are not semantic failures. Draft advice remains distinct from published actions.
- Actual desktop worker supervision on synthetic PE data, with cleared display environment, empty PATH and unrelated working directory; preserve accepted evidence, resource limits and cleanup, including the installed binary.
- Window close/termination during active collection, child reaping and no subsequent guarded reads or action publication.
- Private synthetic sentinels in safe-getter labels/tooltips/clipboard/errors/exports and actual externally read accessible names/descriptions; positive nonempty exposed values and two deliberate leak controls prevent vacuous privacy passes. Preserve fixture content/modes/timestamps and no unexpected sidecars.
- GUI renderer initialization is not treated as evidence about a game's GPU, runtime selection or capabilities.
- Installation with spaces in user-local paths, valid desktop entry, checkout-independent launch, and uninstall preserving application registration/history data.

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Installed application-menu launch | UI-01 | Staged entry validation does not prove integration with the user's actual menu/session | Launch the installed app from the menu outside the checkout and confirm library-first startup and working assessment selection |
| Readable keyboard-driven report exploration | UI-02 | Widget assertions alone do not establish usability | Navigate library → Assess → group → finding → expanded evidence using keyboard; resize and scroll, checking focus, labels and context retention |
| System/Light/Dark on the target desktop | UI-02, D-09–D-11 | Real settings-service/theme behavior depends on the desktop/session | Exercise all three appearance modes and system preference changes; verify text, focus and finding states remain readable |
| Partial/new-attempt/previous-result clarity | UI-03 | Human interpretation of the result hierarchy needs direct review | Use synthetic scenarios to distinguish partial data, a blocked or aborted new attempt, and a labeled previous report |
| Wayland/X11 and accessibility claims | UI-01, UI-02 | Environment-specific acceptance and screen-reader usability cannot be inferred from headless widget tests or synthetic AT-SPI value observations | Record which backends were exercised. Verify assistive-technology behavior on a suitable system before claiming it; Orca was unavailable during research |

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
