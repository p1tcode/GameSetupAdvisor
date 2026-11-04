# Phase 1: Desktop Assessment Workspace - Context

**Gathered:** 2026-11-02
**Status:** Execution in progress; display-backend clarification added 2026-11-03

<domain>
## Phase Boundary

Deliver a usable Linux desktop application over the existing discovery and assessment capabilities. Users select a discovered installation, explicitly request assessment, navigate a readable overview to findings and evidence, and understand loading, empty, partial, blocked, aborted and failed outcomes. Preserve the existing CLI/text/JSON behavior, guarded read-only collection, privacy and evidence distinctions.

This phase owns UI-01, UI-02, UI-03, CORE-01, SAFE-01 and SAFE-02 in `.planning/REQUIREMENTS.md`. It is the first phase of the new GSD cycle, not a recreation of historical source phases. The current limited/draft-only assessment can supply this desktop slice. Broader versioned knowledge, reusable whole-setup decisions, priority policy and expanded desktop history retain their later roadmap ownership.

</domain>

<decisions>
## Implementation Decisions

### Overview and drill-down
- **D-01:** Open a completed assessment as a compact setup summary with grouped findings and visible coverage gaps. Present detail progressively rather than as an undifferentiated text report.
- **D-02:** Group findings by setup area: game settings, launcher, runner/compatibility, graphics components, and system/display. Each section exposes its findings and coverage.
- **D-03:** Selecting a finding opens a side-by-side detail pane while the grouped findings remain visible. Preserve the user's place and context when changing the selected finding.
- **D-04:** The detail pane initially shows a short explanation, the affected setting, available value and origin, and uncertainty. Source citations, version checks and collection diagnostics expand on demand. Render established facts and explanations rather than inventing scores, impact or confidence.

### Progress and incomplete results
- **D-05:** Show compact, named progress stages backed by actual work, such as checking the game, collecting evidence and assessing results, together with elapsed time. A detailed activity feed is not the default presentation.
- **D-06:** Open usable partial results directly as a report, with a clear Partial result banner, a short explanation, and gap indicators on affected setup sections.
- **D-07:** When a running game blocks assessment, explain the reason and the next action, and provide a user-initiated Retry. Waiting for game exit and automatically offering or starting a new run was not selected.
- **D-08:** If a new attempt fails or is aborted, keep the prior completed report available during the same session, clearly labeled as the previous result. Show the new attempt's outcome separately and retain each result's installation identity. This is session continuity, not a new persistent-history feature.

### Desktop feel and installation
- **D-09:** Use a tailored desktop workspace with consistent, restrained styling and readable report panels across Linux desktop environments. Matching every system-native visual convention is not the governing design goal.
- **D-10:** Follow the system's light/dark preference initially and provide an application override with Light, Dark and System choices.
- **D-11:** Use balanced readable density: readable text, moderately compact finding rows and clear section spacing, with technical depth in the detail pane.
- **D-12:** Deliver local installation with an application-menu launcher for the first usable desktop version. Keep the CLI available separately. A portable-only or checkout-command-only desktop deliverable was not selected.

### Game selection and startup
- **D-13:** Open the game library when the application launches and discover available games through the existing supported discovery mechanisms.
- **D-14:** Present one unified list of discovered games, with clear launcher and installation identity labels, rather than separate launcher sections or tabs.
- **D-15:** Keep multiple discovered installations independently selectable as separate labeled entries. Do not implicitly collapse installations by game title.
- **D-16:** Selecting a game prepares its workspace; assessment starts through an explicit Assess button. Changing the selection alone does not start collection.

### Display backend — execution clarification, 2026-11-03
- **D-17:** Native Wayland is the preferred way of driving the application. Keeping Xvfb is acceptable for validating X11 support only. Wayland behavior must be exercised explicitly; an Xvfb/X11 pass does not establish native Wayland acceptance. Xvfb is test infrastructure, not a requirement for using the desktop application.
- **User's clarification:** “it is fine to have if it is only for validating x11 support, but wayland is the prefered way of driving the application.”

### Agent's Discretion and Open Technical Choices

The final discussion review explicitly left the toolkit, core integration and packaging technology to research and planning within the choices above. No particular framework, IPC protocol or package format was selected.

- Choose a desktop implementation compatible with the Rust/Linux core, host process visibility and existing inspection-worker behavior.
- Define the integration boundary, responsive small-window adaptation of the detail pane, keyboard/focus behavior, typography, spacing, iconography and detailed visual tokens consistent with UI-02 and these decisions.
- Select a practical installation mechanism that supplies a working application-menu launcher and preserves the command-line entry points.
- Design UI/state verification around actual structured outcomes and representative synthetic fixtures. Existing safety and report-contract verification remains relevant.
- Preserve clear loading, empty, blocked, aborted and failure states; exact copy and controls beyond Assess and Retry can be refined during UI design.

</decisions>

<execution_preferences>
## Native Testing Courtesy — 2026-11-03

The user permits opening the application but asks that testing be minimally intrusive while using the PC, especially while gaming. Repeated windows and focus stealing are disruptive. The user moved active implementation work to the background.

- Prefer background builds, contracts and other non-GUI checks; use isolated Xvfb only for X11 validation.
- Batch the minimum necessary host-Wayland checks after non-GUI checks pass. Avoid redundant launches, diagnostic popups and intentional desktop activation/focus requests.
- A compositor may focus a newly mapped window regardless of test intent. Coordinate a short testing window before checks that need visible host windows or focus-sensitive interaction; leave those checks explicitly pending until exercised.
- Do not change the user's compositor rules, focus policy, other applications or gaming session to accommodate testing. Preserve normal user-initiated application launch behavior.
- Keep actual host-Wayland evidence distinct from isolated/headless/X11 results. Minimized disruption never authorizes skipped checks to be reported as passed.

This is an execution preference, not an additional application feature or permission to weaken the UI acceptance contract.

**Temporary away-window authorization — 2026-11-04:** The user said, “you dont have to be quiet for now, i will not use my pc for a while.” Necessary owned desktop tests, including host-Wayland windows, may run during this current work session once their local prerequisites/checks pass. Batch launches and close owned windows promptly. This does not authorize changes to other applications, compositor policy, private data or packages, nor establish manual acceptance. Restore normal nonintrusion coordination when the user indicates they are using the PC again, requests a pause, or this session ends.
</execution_preferences>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Product scope and explicit user choices
- `.planning/PROJECT.md` — existing baseline, confirmed product direction, constraints and open technical choices.
- `.planning/REQUIREMENTS.md` — Phase 1 ownership: UI-01, UI-02, UI-03, CORE-01, SAFE-01 and SAFE-02.
- `.planning/ROADMAP.md` — Phase 1 goal, five observable success criteria and boundaries with later phases.
- `.planning/intel/USER-CONTEXT.md` — the user's readability problem, explicit desktop selection and planning approval.
- `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md` — agreed requirements in §§1 and 10, assessment-versus-presentation separation, and distinction between agreed direction and proposed architecture.
- `docs/decisions.md` — scope corrections, deterministic core, declared-network permission and recommendation withdrawal history.

### Current workflows and report semantics
- `docs/usage.md` — discovered-game selection, commands, profiles and input sources.
- `docs/phase3.md` — automatic collection, report semantics, coverage and supported launcher subsets.
- `docs/process-guard.md` — guard admission and blocked/aborted collection behavior.
- `docs/advice.md` — current draft preview, evidence and recommendation status semantics.

### Implementation guidance
- `.planning/codebase/CONVENTIONS.md` — typed errors/evidence, redaction, deterministic contracts and separation of rendering from evaluation.
- `.planning/codebase/STRUCTURE.md` — library, CLI, collection, guard, worker and test integration locations.
- `.planning/codebase/STACK.md` — Rust/Linux runtime, synchronous collection, worker limits and absence of an existing UI framework.

The maps describe the implemented baseline as of 2026-11-01. Their older product-wide offline wording is superseded by the explicit network correction in `.planning/PROJECT.md` and `docs/decisions.md`; it does not create a new networking feature in this desktop phase.

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `src/lib.rs` and its exported subsystems provide reusable application/domain behavior beneath both CLI binaries.
- `src/collection/mod.rs`, `src/collection/discovery.rs` and `src/collection/model.rs` provide discovery, selected-game analysis and structured game/report/coverage models for the library and report views.
- `src/model.rs`, `src/advice/model.rs` and `src/advice/mod.rs` provide typed findings, evidence and current assessment/advice results; the UI should consume their semantics rather than parse rendered CLI text.
- `src/reports.rs`, `src/collection/presentation.rs` and `src/advice/presentation.rs` separate existing rendering from evaluation and provide wording/contract references.
- `src/privacy.rs` provides redacted value behavior; installation labels and evidence displays must respect existing privacy contracts.

### Established Patterns
- One Rust package exposes a library and two CLI aliases. There is no existing UI framework or reusable visual component library.
- Structured report outcomes and typed diagnostics distinguish complete/partial/blocked/aborted/failed behavior and unknown evidence; preserve those distinctions in UI states.
- Collection uses synchronous I/O, a polling process guard and a bounded inspection subprocess. The interface must remain usable while this work runs; research must select the appropriate integration mechanism.
- Domain evaluation is deterministic and collection-independent. UI presentation must preserve the CLI's conclusions for equivalent facts and knowledge.
- Ordered data, explicit schema evolution, synthetic fixtures and intentionally reviewed goldens are established testing conventions.

### Integration Points
- `src/cli/mod.rs`, `src/main.rs` and `src/bin/gsadvisor.rs` define existing entry/dispatch behavior and both CLI names.
- `src/guard/mod.rs` and `src/guard/procfs.rs` control selected-game collection admission and host visibility.
- `src/inspection/worker.rs` re-executes the invoking binary through a hidden worker entry intercepted in `src/cli/mod.rs`. Desktop startup and installation must preserve a valid worker dispatch path; choose the mechanism during research/planning.
- `tests/cli_contract.rs`, `tests/collection_contract.rs`, `tests/report_contract.rs` and the subsystem tests protect existing behavior; new desktop verification should complement those contracts.
- `scripts/validate.py`, `.cargo/config.toml` and `.github/workflows/ci.yml` define the shared validation path. UI build/test integration must be planned explicitly.

</code_context>

<specifics>
## Specific Ideas

- User-facing actions discussed explicitly: Assess and Retry.
- Initial information hierarchy: selected setup summary → setup-area group → finding → concise explanation/key facts → expandable technical evidence.
- Keep the selected finding's context visible beside its details and label earlier results distinctly when a new attempt fails.
- No reference application, screenshot or mockup was supplied. The visual direction is a restrained, tailored desktop workspace with balanced density.

</specifics>

<deferred>
## Deferred Ideas

None — discussion stayed within phase scope. Existing later roadmap work retains its assigned phase; no new deferred feature was introduced.

</deferred>

---

*Phase: 01-desktop-assessment-workspace*
*Context gathered: 2026-11-02*
