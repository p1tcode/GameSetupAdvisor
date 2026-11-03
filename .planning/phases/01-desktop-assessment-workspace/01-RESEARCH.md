# Phase 01: Desktop Assessment Workspace — Research

**Researched:** 2026-11-02  
**Domain:** Rust/Linux desktop presentation over guarded synchronous collection  
**Confidence:** MEDIUM overall; HIGH for the selected crate identities and tested integration seams. Native product acceptance and one dependency-policy decision remain open.

**Execution-time clarification, 2026-11-03:** The dated backend addendum at the end supersedes the earlier X11-only test commands/display-provisioning recommendations. The original research and probes below remain historical evidence. The actual 01-01 approval is in `docs/desktop-dependencies.md`; neither that approval nor this addendum establishes implementation/native acceptance.

<user_constraints>
## User Constraints (from CONTEXT.md)

The following decisions and discretion text are copied verbatim. [VERIFIED: .planning/phases/01-desktop-assessment-workspace/01-CONTEXT.md:18-50,119-121]

<!-- DATA_7e9a2b4c_START -->
### Locked Decisions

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

### Agent's Discretion and Open Technical Choices

The final discussion review explicitly left the toolkit, core integration and packaging technology to research and planning within the choices above. No particular framework, IPC protocol or package format was selected.

- Choose a desktop implementation compatible with the Rust/Linux core, host process visibility and existing inspection-worker behavior.
- Define the integration boundary, responsive small-window adaptation of the detail pane, keyboard/focus behavior, typography, spacing, iconography and detailed visual tokens consistent with UI-02 and these decisions.
- Select a practical installation mechanism that supplies a working application-menu launcher and preserves the command-line entry points.
- Design UI/state verification around actual structured outcomes and representative synthetic fixtures. Existing safety and report-contract verification remains relevant.
- Preserve clear loading, empty, blocked, aborted and failure states; exact copy and controls beyond Assess and Retry can be refined during UI design.

### Deferred Ideas (OUT OF SCOPE)

None — discussion stayed within phase scope. Existing later roadmap work retains its assigned phase; no new deferred feature was introduced.
<!-- DATA_7e9a2b4c_END -->
</user_constraints>

<!-- DATA_c3f8d621_START -->
## Summary

**Recommend GTK4 through `gtk4` 0.11.5, with `libadwaita` 0.9.2, a separate desktop binary, direct Rust library calls on one background collection thread, and a user-local native installation.** This is the research recommendation, not a user-selected toolkit. GTK supplies text widgets, keyboard/focus semantics and accessibility; libadwaita supplies cross-desktop light/dark handling and adaptive split navigation. Use these as building blocks for the agreed tailored report workspace, not as a requirement to reproduce a GNOME settings application. [CITED: https://gtk-rs.org/gtk4-rs/stable/latest/book/accessibility.html] [CITED: https://gtk-rs.org/gtk4-rs/stable/latest/book/libadwaita.html]

The core already exposes structured discovery and automatic reports. Preserve that pipeline, including its separate settings/advice/component-context outputs; add a presentation projection, not another evaluator. Successful automatic collection currently remains partial: the source maps guard terminal states and otherwise uses the exact fallback `_ => AnalysisStatus::Partial,`. The new desktop must not substitute a green all-clear for that result. [VERIFIED: src/collection/mod.rs:40-44,109-128,169-175,213-263]

A scratch GTK-linked executable successfully ran the real discovery → background analysis → self-reexecuted PE worker path with synthetic input, unchanged worker limits, cleared worker environment and no display available to the child. Native initialization/theme queries also succeeded on both local Wayland and X11. **The dependency gate is not yet green:** GTK's build graph needs review of `target-lexicon` 0.13.5's `Apache-2.0 WITH LLVM-exception`. Put a narrowly scoped human license-policy checkpoint before adopting dependencies; do not waive the gate. [VERIFIED: session probes P2–P4 below]

**Primary recommendation:** Plan a thin, host-native GTK/libadwaita workspace around the existing collector, with early shared worker dispatch, real stage notifications, installation-keyed session continuity, and separately enforced core, GUI and installed-package checks.

## Architectural Responsibility Map

This is the proposed allocation of responsibilities, not an implemented desktop architecture. [ASSUMED] (A1)

| Capability | Primary Tier | Secondary Tier | Rationale |
|---|---|---|---|
| Library, selection, grouped findings, detail navigation | Native client/main thread | Pure presentation projection | Widgets own interaction, never collection or rule decisions |
| Attempt identity, prior report, loading/outcome transitions | Toolkit-independent application state | Native client | Test state changes without a display |
| Discovery and explicit Assess/Retry | Local application service/background thread | Existing collection library | Keep synchronous I/O off GTK; serialize collection requests |
| Guard admission and file stability | Existing local backend | Linux process/filesystem interfaces | UI cannot override admission or reinterpret failures |
| Static PE parsing | Restricted child process | Existing supervisor | Retain descriptor-only input, resource bounds and cleanup |
| Assessment conclusions and draft gating | Existing Rust domain modules | Embedded knowledge | Shared unchanged by CLI and desktop |
| Light/dark preference | libadwaita/native client | Desktop settings service | Appearance IPC is not knowledge retrieval or game evidence |
| Installation and menu registration | Explicit installer | Host desktop | No daemon, container, privileged helper or browser service |
| Existing snapshot storage | Existing storage subsystem | CLI | No automatic desktop report persistence in this phase |

## Project Constraints

- Instruction discovery found no root `AGENTS.md`, `CLAUDE.md`, `.claude/skills` or `.agents/skills`. No agent-specific skills were returned by bootstrap. The phase init succeeded; graph status reported graphify disabled, so no graph relationships were used. These are session observations, not assertions about unseen parent/global files. [VERIFIED: instruction-discovery and GSD init tool outputs]
- Use English; keep core evaluation independent of presentation/host collection; use synthetic fixtures rather than private game data; keep source/review records pinned; do not copy or closely translate copyleft source. Dependencies must pass the repository's policy. Add dependencies only when used. [VERIFIED: CONTRIBUTING.md:3-4,13-26]
- Preserve application unsafe prohibition: `unsafe_code = "forbid"`; preserve the pinned toolchain `channel = "1.99.1"`. Use safe Rust bindings, not custom GTK FFI or unsafe environment mutation in threaded tests. [VERIFIED: Cargo.toml:36-37; rust-toolchain.toml:1-4]
- Run the shared gate, `python3 scripts/validate.py`; maintain strict linting and deliberate schema/golden regeneration. Tests must not rewrite expected contracts. [VERIFIED: CONTRIBUTING.md:8-10,28-31]
- Do not use the contributor link to the old root plan as a new requirement input. Current product context explicitly excludes it. Declared public networking is permitted at product level, but this phase adds no remote knowledge engine, telemetry or uploads. [VERIFIED: .planning/PROJECT.md:37-43,49-54,74-83]
- Keep existing snapshot content/identities, draft status, CLI behavior and read-only collection. Later knowledge, decision, priority and desktop-history work remains later-phase work. [VERIFIED: .planning/ROADMAP.md:35-37,108-114]

<phase_requirements>
## Phase Requirements

Descriptions below are the current requirements, copied verbatim; the implementation columns are recommendations. [VERIFIED: .planning/REQUIREMENTS.md:30-32,40-42]

| ID | Description | Research Support |
|---|---|---|
| UI-01 | User can launch a desktop application on the existing Linux target, select a discovered game and start automatic assessment without entering settings manually or using a terminal/external browser as the primary interface. | Native launcher/install; direct discovery API; explicit Assess |
| UI-02 | User can read a structured setup overview, move from a finding to its available evidence/coverage and back, and operate that path with keyboard navigation and ordinary window resizing/scrolling without losing essential labels or controls; the report is not one dense CLI-text block. | Standard accessible widgets, adaptive split navigation, structured projection and native checks |
| UI-03 | User can distinguish loading, empty discovery, partial, blocked, aborted and failed outcomes; guard completion is separate from assessment completeness, and unavailable evidence is not presented as an all-clear result. | Orthogonal attempt/report/guard state; preserved partial evidence and coverage |
| CORE-01 | User can continue using both existing CLI names and their text/JSON workflows; for the same captured facts and knowledge, desktop and CLI expose consistent assessment conclusions and preserve documented status/schema semantics or explicitly version an incompatible change. | Additive observer API; unchanged reports/evaluators; both-binary and schema/history regression gates |
| SAFE-01 | Using the desktop or expanded collectors preserves unprivileged, bounded, read-only collection and selected-game guard admission: inspected content is never executed, game/launcher/runner/system settings are never changed, interrupted captures publish no actions and unverified launcher detection remains disclosed. | Early worker dispatch, single guarded operation, installed-worker/lifecycle tests |
| SAFE-02 | Desktop reports, shareable text/JSON and snapshot payloads retain redaction of private paths, account identifiers, raw launch commands and disallowed raw values; manual assertions, included/configured/historical evidence and unknown runtime use remain distinguishable. | Private handles outside widgets; allowlisted display DTOs; provenance and leak tests |
</phase_requirements>

## Standard Stack

### Core

| Library/tool | Version / publication | Purpose | Decision and provenance |
|---|---|---|---|
| Rust/Cargo | 1.99.1, installed | Existing implementation/build | Retain `rust-version = "1.99.1"`, edition `"2024"`. [VERIFIED: Cargo.toml:2-7; session P1] |
| `gtk4`, Cargo alias `gtk` | **0.11.5**, 2026-09-20 | Native widgets, text layout, accessibility, main loop | MIT Rust bindings; registry declares Rust 1.92 minimum. Official gtk-rs identity plus legitimacy `OK`; scratch build passed. [VERIFIED: crates.io API, package-legitimacy check, P2] [CITED: https://github.com/gtk-rs/gtk4-rs] |
| `libadwaita`, Cargo alias `adw` | **0.9.2**, 2026-07-07 | StyleManager, navigation split views, breakpoints, status/banner building blocks | MIT bindings; declared dependency on `gtk4 ^0.11` matches selected GTK bindings. Do not infer its MSRV from missing registry metadata; compatibility was positively tested with the pinned toolchain. [VERIFIED: crates.io API, package-legitimacy check, P2] [CITED: https://gtk-rs.org/gtk4-rs/stable/latest/book/libadwaita.html] |
| Native GTK / libadwaita | Local **4.24.1 / 1.10.0** | Dynamically linked desktop runtime | Recommend deployment baseline GTK 4.14 / libadwaita 1.5, while restricting direct GTK binding APIs to the `v4_12` feature. Libadwaita 1.5's Ubuntu package requires GTK >=4.13.4; Ubuntu 24.04 publishes GTK 4.14.2 and libadwaita 1.5.0. [VERIFIED: P1] [CITED: https://packages.ubuntu.com/noble/libgtk-4-dev] [CITED: https://packages.ubuntu.com/noble/libadwaita-1-dev] |

### Supporting

- Use the standard library's thread, bounded message channel and monotonic clock for the application service. Reuse GTK's re-exported GLib/GIO rather than adding another async runtime or message framework. GTK's official guide requires keeping widgets on the initialized thread and moving heavy work off it. [CITED: https://gtk-rs.org/gtk4-rs/stable/latest/book/main_event_loop.html]
- Retain existing serialization, typed errors, test fixtures and dependency lockfiles; no additional JSON, rule-engine, database or HTTP package is needed for this desktop slice. Existing dependencies are declarations `serde`, `serde_json`, `schemars`, `sha2`, `toml`, `rustix`, `object`, `rusqlite`, with development dependencies `jsonschema` and `tempfile`; this phase does not propose upgrading them. [VERIFIED: Cargo.toml:13-26]
- Use Rust's existing test harness plus a **new single-process native GUI test harness**, and existing Python-standard-library validation conventions. Avoid a new GUI testing crate until a demonstrated requirement needs one. [VERIFIED: scripts/validate.py:15-17,44-64; tests/cli_contract.rs:1-13,44-53]

### Small credible comparison

| Stack | Strongest case | Decision for this phase |
|---|---|---|
| **GTK4 0.11.5 + libadwaita 0.9.2** | Native text/accessibility/focus; cross-desktop style preference; adaptive containers; matches installed host libraries. | **Use**, conditional on the scoped license-policy checkpoint below. Build, widget signals, theme changes and core/worker linkage were tested. [CITED: https://gtk-rs.org/gtk4-rs/stable/latest/book/accessibility.html] [VERIFIED: P2–P4] |
| egui/`eframe` **0.37.0** + `egui_kittest` **0.37.0**, published 2026-10-15 | Strong tailored all-Rust UI, standard widgets expose AccessKit information, headless semantic UI tests. MIT/Apache Rust packages; minimum Rust 1.95. | Not selected: tested graph failed existing font-license and unmaintained-dependency gates. Linux System appearance also needs an extra bridge: winit 0.30.13 explicitly documents X11 theme querying as unsupported and Wayland as overrides-only. Do not claim egui cannot implement this UI. [VERIFIED: crates.io API, P5] [CITED: https://github.com/emilk/egui/blob/0.37.0/docs/accessibility.md] [CITED: https://docs.rs/winit/0.30.13/winit/window/struct.Window.html#method.theme] |
| `iced` **0.14.0**, published 2025-12-07 | Elm-inspired update/view model; declared Linux theme-detection, X11/Wayland and software/GPU renderer choices; MIT, Rust 1.88 minimum. | Credible alternative, but unnecessary state/runtime abstraction here compared with the positively tested native stack. Its full dependency graph and native accessibility behavior were **not** tested; no absence-of-support claim is made. [VERIFIED: crates.io API, package-legitimacy check] [CITED: https://github.com/iced-rs/iced/blob/0.14.0/Cargo.toml] |

### Dependency declaration to plan

**Proposed, not applied.** Keep desktop dependencies optional and the existing CLI default untouched. Use the indicated API features, not dependency-wide all-features. A project `--all-features` build enables the desktop feature, not every possible upstream GTK API. [ASSUMED] (A1)

```toml
[features]
default = []
desktop = ["dep:gtk", "dep:adw"]

[dependencies.gtk]
package = "gtk4"
version = "=0.11.5"
optional = true
features = ["v4_12"]

[dependencies.adw]
package = "libadwaita"
version = "=0.9.2"
optional = true
features = ["v1_5"]

[[bin]]
name = "gsadvisor-desktop"
path = "src/bin/gsadvisor_desktop.rs"
required-features = ["desktop"]
```

The API feature choices were compiled in P2. The new feature, target name and path above are proposed values, **not existing repository constants**. Do not introduce a second application workspace or UI framework in this phase. [VERIFIED: P2] [ASSUMED] (A1)

## Package Legitimacy Audit

The crates registry was queried with `cargo search` and its version API; each listed package returned `OK` from `query package-legitimacy check --ecosystem crates`. Package identities were cross-checked against official project documentation/repositories. Downloads below are the seam's `weeklyDownloads` signal, not an independent popularity study. [VERIFIED: package-legitimacy and registry tool outputs]

| Package | Registry | Age | Downloads signal | Source repository | Verdict | Disposition |
|---|---|---|---|---|---|---|
| `gtk4` | crates.io | Since 2019-07-25 | 143,873/week | gtk-rs/gtk4-rs | OK | Selected; dependency-policy checkpoint first |
| `libadwaita` | crates.io | Since 2021-06-23 | 55,463/week | GNOME World/Rust/libadwaita-rs | OK | Selected; same checkpoint |
| `target-lexicon` | crates.io | Since 2018-05-24 | 8,835,649/week | bytecodealliance/target-lexicon | OK | Transitive build dependency; license review required |
| `eframe` | crates.io | Since 2021-01-04 | 553,264/week | emilk/egui | OK | Compared, not selected |
| `egui_kittest` | crates.io | Since 2024-12-16 | 91,301/week | emilk/egui | OK | Compared, not selected |
| `iced` | crates.io | Since 2019-05-29 | 57,594/week | iced-rs/iced | OK | Compared, not selected |
| `dark-light` | crates.io | Since 2021-02-18 | 70,659/week | rust-dark-light/rust-dark-light | OK | Investigated for egui Linux appearance; not needed with StyleManager |

**SLOP removals:** none. **SUS packages:** none. `OK` establishes legitimacy, not license-policy acceptance. Node postinstall checks are inapplicable to this Cargo-only recommendation. [VERIFIED: package-legitimacy outputs]

**Required checkpoint before dependency adoption:** Review a version-scoped allowance for `target-lexicon` **0.13.5** (published 2026-02-15), whose declared license is `Apache-2.0 WITH LLVM-exception`. Keep the existing policy intact until approved. The upstream license contains the LLVM exception; do not mislabel it as plain Apache-2.0 or globally disable license checking. [VERIFIED: crates.io API; P2] [CITED: https://github.com/bytecodealliance/target-lexicon/blob/main/LICENSE]

Actual failed scratch gate output, not an inference from missing metadata:

```text
error[rejected]: failed to satisfy license requirements
41 │ license = "Apache-2.0 WITH LLVM-exception"
   │ rejected: license is not explicitly allowed
advisories ok, bans ok, licenses FAILED, sources ok
```

[VERIFIED: P2, cargo-deny output against unchanged repository policy]

The native GTK library is LGPL and native libadwaita declares `LGPL-2.1-or-later`; the Rust bindings are MIT. Prefer distro-managed dynamic libraries, retain licensing notices, and have the checkpoint acknowledge the native-library boundary too. This research is not a legal attestation. No copyleft implementation source needs copying into the application. [CITED: https://docs.gtk.org/gtk4/overview.html] [CITED: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/index.html]

For comparison, the egui probe actually failed on the bundled-font expression `(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0` and advisories `RUSTSEC-2026-0370`, `RUSTSEC-2026-0371`, `RUSTSEC-2026-0372` in its D-Bus/AccessKit graph. Its separate wildcard error came from the scratch path dependency lacking a version, **not from egui**. Do not turn these results into an assertion of an exploitable vulnerability or universal incompatibility. [VERIFIED: P5]

## Existing APIs and Exact Domain Semantics

### Callable seams

| Existing seam, quoted verbatim | Planning use |
|---|---|
| `pub fn discover() -> Result<(Vec<Game>, DiscoveryReport), &'static str>` [VERIFIED: src/collection/mod.rs:40-44] | Background startup/refresh; retain private handles outside widgets, project summaries for display |
| `pub fn analyze(game: &Game) -> Result<AutomaticReport, &'static str>` [VERIFIED: src/collection/mod.rs:109-120] | One explicitly requested analysis; additive observer overload can preserve this signature |
| `pub fn assess(r: &AutomaticReport, preview: bool) -> Result<Report, &'static str>` [VERIFIED: src/advice/mod.rs:420-422] | Existing advice behavior; normal collection already calls with `false`, do not silently enable preview |
| `pub fn builtin() -> Result<Self, &'static str>` and `pub description: String,` [VERIFIED: src/catalog.rs:14-25,66-71] | Attach an existing rule description to current-session setting rows by exact rule identity; no title-based inference |
| `pub fn entry(arguments: &[String]) -> i32` [VERIFIED: src/inspection/worker.rs:27-40] | Shared early hidden-mode dispatch in the desktop executable |

Both existing binary names and paths are explicitly declared: `name = "gamesetupadvisor"`, `path = "src/main.rs"`, `name = "gsadvisor"`, `path = "src/bin/gsadvisor.rs"`. Both wrappers invoke `cli::run();`. Keep them separate from the new desktop target. [VERIFIED: Cargo.toml:28-34; src/main.rs:1-5; src/bin/gsadvisor.rs:1-6]

### Source-of-truth vocabulary — do not invent serialized states

- Report status, verbatim: `Completed, Partial, Blocked, Aborted, Failed`; serialization uses `#[serde(rename_all = "snake_case")]`. Existing analysis exit mapping is `AnalysisStatus::Completed => 0`, `AnalysisStatus::Partial => 3`, `AnalysisStatus::Blocked => 4`, `AnalysisStatus::Aborted => 5`, `AnalysisStatus::Failed => 1`. Usage errors are separate from an assessment envelope. [VERIFIED: src/model.rs:8-24; src/cli/mod.rs:232-259]
- Guard state, verbatim: `Ready, Preflight, Monitoring, Inspecting, Completed, Aborted, Blocked, Failed`; reason: `TargetRunning, MissingInsight, HostVisibility, MonitorStale, InvalidTarget`. These are not the UI's loading/empty states and must not be flattened into a Boolean success flag. [VERIFIED: src/guard/mod.rs:23-43]
- Evidence kinds, verbatim: `Included, Configured, HistoricallyObserved`; origins, verbatim: `Manual, Environment, LaunchOptions, CompatConfig, LauncherConfig, SystemDetection, RunnerMetadata, GameConfig, BinaryInspection, Unavailable`. `Fact<T>` contains `pub value: Option<T>`, `pub origin: Origin`, `pub kind: FactKind`. Retain all three meanings. [VERIFIED: src/model.rs:25-41,198-204]
- Setting values, verbatim: `Boolean(bool), Integer(i32), CompatFlags(BTreeSet<CompatFlag>), Unknown`. An absent optional value is not a Boolean false, a default, or an unsupported value. Existing automatic presentation distinguishes `None => "unspecified"` and `Some(SettingValue::Unknown) => "unknown (unsupported value)"`. [VERIFIED: src/model.rs:179-191; src/collection/presentation.rs:20-28]
- Collection areas, verbatim: `Discovery, Launcher, Runner, Prefix, Game, System, Tools`. Collection issues, verbatim: `Missing, Unreadable, UnsafePath, Changed, TooLarge, Limit, UnsupportedFormat, Cancelled, Ambiguous, UnknownVersion, UnsupportedChain, NotCollected, SelectionLimit, RuntimeUnknown, ComponentIdentityUnknown, LauncherChainsUnverified`. Map these losslessly to user-facing labels and groups. [VERIFIED: src/collection/model.rs:30-56]
- Advice status, verbatim: `Draft, Recommended, Conditional, NeedsEvidence, CollectionIncomplete`. `pub action: Option<Action>` is published advice; `pub proposed_action: Option<Action>` is an explicit preview only. Ordinary automatic collection sets `report.advice = Some(crate::advice::assess(&report, false)?);`. [VERIFIED: src/advice/model.rs:67-75,101-118; src/collection/mod.rs:262-263]
- Automatic envelope definitions, verbatim: `vocabulary!(AutomaticSchemaVersion { V2 });` and `AutomaticAssessment`. Its optional extensions use `#[serde(default, skip_serializing_if = "Option::is_none")]`. Do not add UI progress, selection, timestamps or theme preferences to this serialized domain model. [VERIFIED: src/collection/model.rs:65-68,174-206]

### Data to expose, not reconstruct

| Model | Existing useful fields / interpretation |
|---|---|
| Discovery | `Game` carries private paths and local identity and intentionally lacks Debug/serialization; `GameSummary` exposes `key`, `title`, `instance`, `build`. `DiscoveryReport` separates games, support tools, instances and coverage. [VERIFIED: src/collection/model.rs:97-145] |
| Automatic report | Independent `status` and `guard`; collected `facts`, launch chain, runner/platform/runtime declarations, setting sources, system data, tool/game declarations, observations, binaries, NVAPI context, coverage, setting assessments, source references and knowledge identity. Read this structured object directly. [VERIFIED: src/collection/model.rs:174-207] |
| Setting findings | `SettingReport` retains `rule_id`, `rule_version`, review, availability, configured fact, documented default, assessment, reasons, recommendation, sources and optional resolution. Multiple rules may describe a setting; preserve rule identity instead of merging by setting label. [VERIFIED: src/model.rs:370-402] |
| Advice findings | Basis, rationale, limitations, missing prerequisites, source IDs, comparisons and gated actions are already present. Do not generate new explanations of gameplay benefit. [VERIFIED: src/advice/model.rs:101-128] |
| Binary/component evidence | `FileReport` contains `slot`, optional identity/hash/evidence/issue; `PeEvidence` retains distinct `configured_use`, `runtime_use`, `component_identity`. NVAPI exposes exact-artifact match separately from effective-copy/runtime fields. [VERIFIED: src/inspection/model.rs:83-96,139-146; src/collection/nvapi.rs:116-152] |
| Coverage | A `Gap` is `pub area: Area`, `pub source: String`, `pub issue: CollectionIssue`. It is a list of known gaps, **not a complete denominator of all possible checks**. The later whole-setup coverage ledger is not implemented by displaying these gaps. [VERIFIED: src/collection/model.rs:72-76] [VERIFIED: .planning/ROADMAP.md:35,50-55] |

### Installation identity and privacy

The existing key hashes launcher-local identity plus installation path and prefixes the instance; its final expression is `format!("{}-{public}{}", instance.id, &digest[..12])`. Use the full existing key as the opaque selection/session identity. Display title + launcher/installation type + disambiguating public key, not the private location. Equal titles must remain separate rows. Do not invent a title/store-ID-based alternative identity or claim the shortened digest is a mathematically collision-free identifier. [VERIFIED: src/collection/discovery.rs:230-244; src/collection/model.rs:97-130]

`PrivatePath` serializes/debugs as the exact placeholder `"$GAME"`; raw access is `pub(crate)`. `VersionLabel` also filters unrecognized strings through `public_label()` and emits `"unknown"`. Keep those boundaries, including in tooltips, accessibility names, error banners and debug output. [VERIFIED: src/privacy.rs:23-42; src/versions.rs:117-144]

## Architecture Patterns

### System Architecture Diagram

Proposed data flow; the guard and worker boxes reuse the existing implementation rather than new replacements. [ASSUMED] (A1)

```text
Application-menu launch
        |
        v
Early argument dispatch -- internal worker mode? -- yes --> hardened PE worker --> exit
        | no
        v
GTK main loop --> library discovery request --> single application worker thread
        ^                                          |
        | redacted summaries                       v
        +------------------------------------ existing discovery
        |
Select installation --> prepared workspace (NO collection)
        |
Explicit Assess / Retry --> immutable key + attempt token --> application worker
                                                               |
                                                     resolve/revalidate identity
                                                               |
                                                   guard permits collection?
                                                    /                    \
                                                   no                    yes
                                                   |                      |
                                            blocked outcome      guarded config/system reads
                                                   |                      |
                                                   |             serial bounded PE subprocesses
                                                   |                      |
                                                   |                 guard finishes
                                                   |                      |
                                                   |              existing evaluators
                                                   |                      |
                                                   +------> typed report / sanitized error
                                                                    |
GTK main loop <--- terminal result + coalesced real progress <--------+
        |
        +--> installation-keyed session reducer
                     | valid current report --> overview + groups + detail
                     | failed/aborted       --> outcome + labeled previous report
                     +-----------------------> no automatic snapshot writes

Appearance: GTK/libadwaita <--> host desktop settings service
External host boundary: existing collectors --> permitted procfs/config/static files
```

### Pattern 1: one application worker; GTK owns widgets

Use one application-level collection operation at a time. Run discovery and analysis on a dedicated standard-library thread, with an opaque selected handle/key and immutable attempt token. Disable Assess/Retry while busy. Selecting another installation may change the viewed workspace, but must neither start a second job nor relabel the first job's eventual result. Keep GTK objects and `Rc<RefCell<...>>` state on the main thread; send only owned Rust data across the boundary. [ASSUMED] (A1) [CITED: https://gtk-rs.org/gtk4-rs/stable/latest/book/main_event_loop.html]

Use a bounded terminal-result channel and a coalesced latest-progress slot; drain non-blockingly from a GLib timeout source. Do not call blocking channel receive, thread join, discovery or analysis from a widget signal. A progress callback must never block collection on a full queue or a busy UI. Hold neither a UI lock nor a GTK reference while entering the guard. Native widgets remain usable while the core is in synchronous filesystem work. [ASSUMED] (A1; prototype channel/main-loop handoff tested in P4)

Treat application-worker spawn failure, disconnection and panic as sanitized attempt failures. Never display the panic payload or an arbitrary OS error string. On close during collection, offer wait or explicit quit; test worker cleanup on process exit. Do not add a fake Cancel button that merely abandons the receiver while collecting continues. User-triggered collection cancellation is not necessary to represent guard-triggered abortion. [ASSUMED] (A1)

### Pattern 2: additive progress, not timer-invented progress

The current `analyze` body resolves the root, starts the guard, calls the guarded pipeline, finishes monitoring, then evaluates. There is no progress observer argument in its existing signature. Add an overload/wrapper with a no-op observer for existing callers; keep progress out of serialized reports. [VERIFIED: src/collection/mod.rs:109-128,133-175,213-263]

Proposed event vocabulary and exact insertion points; these names are **new**, not existing domain enum variants. [ASSUMED] (A2)

| Proposed event | Emit when work actually starts |
|---|---|
| `DiscoveringGames` | Entering the existing discovery operation |
| `CheckingInstallation` | Before root resolution/revalidation |
| `CheckingGame` | Immediately before guard preflight |
| `CollectingEvidence` | Only after guard admission, before guarded collector work |
| `AssessingResults` | After `guard.finish(false)`, before settings/component/advice evaluation |

Use monotonic elapsed time from the attempt start and freeze it at completion. A spinner and stage name are sufficient; do not fabricate percentages, expected completion times, or intermediate “checks passed.” Do not emit the collection stage for a preflight block. Optional per-file diagnostics belong in completed evidence details, not a mandatory activity feed. [ASSUMED] (A2; implements D-05)

### Pattern 3: two independent state axes and per-installation continuity

Proposed state owns: discovery outcome; selected full key; current attempt token/key/start/stage/outcome; last successfully finalized report per assessed installation; selected finding/group; scroll/focus restoration; theme choice. “Successfully finalized” includes a usable partial report with completed monitoring; it does not mean complete assessment coverage. Keep the newest attempt outcome separate from the last such report. Do not persist this session map. [ASSUMED] (A3; implements D-06/D-08/D-15)

| Incoming result | Proposed user-visible behavior |
|---|---|
| Discovery empty, no fatal error | Empty library with rescan guidance; still show any discovery gaps/policy exclusions |
| Discovery fails | Discovery failure, not “no games installed” |
| Partial report | Open the report directly; persistent Partial result banner; affected group gap indicators |
| Guard blocks target | Explain stop-game action and explicit Retry; never auto-retry |
| Guard blocks visibility | Explain host visibility/privilege limitation; do not tell the user that stopping the game necessarily fixes it |
| Aborted/failed attempt | Keep previous report, labeled with its installation and capture/attempt context; show new outcome separately |
| Old attempt completes after selection changes | Store it under its own key/token; never place it under the currently selected game's header |

This table is UI policy, not a new report-schema vocabulary. Existing exact domain states remain those quoted above. [ASSUMED] (A3)

### Pattern 4: redacted display DTO, deterministic presentation only

Project `AutomaticReport` into a typed, allowlisted workspace model once per terminal result. Keep the original structured report for drill-down; widgets receive no raw `Game` handle/path and make no host calls. Maintain stable finding IDs composed from installation/report identity and rule identity, plus separately identified observations/component facts. Do not label collected declarations as reviewed recommendations. [ASSUMED] (A1/A3)

Map the agreed five groups as presentation categories: game declarations; launcher/chain/tool declarations; runner/platform/runtime; binary/component/NVAPI context; system/session/display. Route every existing gap to a group or a visible global coverage section; retain a diagnostic fallback for unfamiliar source labels. Show unsupported groups explicitly even with no findings. These categories must not be added to the core `Area` enum just to support layout. [ASSUMED] (A1; group names are locked by D-02)

Reason/issue wording already exists, but important helpers are private: `pub(crate) fn reason_text(reason: Reason) -> &'static str`, `pub(crate) fn value(value: &Option<SettingValue>) -> String`, and `fn issue(issue: CollectionIssue) -> &'static str`. Extract/re-export narrowly scoped presentation helpers or keep the projection within the library; preserve existing text output exactly. Do not parse `collection::text()` or duplicate applicability logic in formatting code. [VERIFIED: src/reports.rs:173-187,276-322; src/collection/presentation.rs:20-50]

Ordinary advice remains unpreviewed. If later UI design includes an explicit draft-preview control, use the existing pure preview API and clearly separate proposals from published actions; this phase does not need that control to satisfy the six assigned requirements. Interrupted advice is withheld by `if r.guard.state != GuardState::Completed`, followed by `f.status = Status::CollectionIncomplete;`, before action assignment. Preserve that order. [VERIFIED: src/advice/mod.rs:381-404] [ASSUMED] (A1: omit preview control initially)

### Pattern 5: accessible adaptive workspace, not custom-painted controls

Use a library list, a grouped findings list and a detail panel built from standard GTK widgets. Use `AdwNavigationSplitView` plus a breakpoint to keep list/detail side by side at normal widths and navigate between them at narrow widths. Keep selection and scroll state in the application, not in widget reconstruction. NavigationSplitView has been available since 1.4 and supports collapsed navigation with a back control. [CITED: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/class.NavigationSplitView.html]

Prescribe logical Tab/Shift-Tab traversal, arrow movement within the list, Enter/Space activation, visible focus, an accessible Back action, wrapped labels, selectable evidence text and independently scrollable report/detail panes. Returning from details restores the finding, not the top of the report. Use restrained application CSS, standard text roles and semantic status labels; color is supplementary. Do not copy the latest `AdwSidebar` examples into a 1.5-floor build: that widget is documented as since 1.9. [ASSUMED] (A4) [CITED: https://gtk-rs.org/gtk4-rs/stable/latest/book/accessibility.html] [CITED: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/index.html]

Use StyleManager's default manager for System, forced light for Light and forced dark for Dark. If the desktop exposes no preference, retain the System choice but explain the light fallback rather than pretending detection succeeded. Preserve high-contrast support. Do not set `GTK_THEME` as an application preference: GTK documents it as a debugging override. Avoid requiring new CSS variables/media queries beyond the chosen runtime floor. [CITED: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/property.StyleManager.color-scheme.html] [CITED: https://docs.gtk.org/gtk4/running.html] [ASSUMED] (A4: fallback copy)

## Worker, Guard and Installation Boundaries

### Worker dispatch is a release-blocking integration seam

The worker constant is exactly `pub const WORKER_FLAG: &str = "--__inspection-worker-v1";`. The parent uses `std::env::current_exe()`, passes parent PID/start identity, calls `.env_clear()`, and passes the already-open file with `.stdin(Stdio::from(file))`. Existing interception is only in `cli::run()`. A new desktop binary that just initializes GTK would therefore re-enter its GUI instead of the worker. [VERIFIED: src/inspection/worker.rs:23-28,157-171; src/cli/mod.rs:27-41]

**Plan a shared argument dispatcher in the inspection facade and call it first in all three entry points**, before GTK/Adwaita initialization, D-Bus registration, theme lookup or argument processing by the UI toolkit. Keep invalid/non-Unicode worker arguments fail-closed. Do not route through PATH, invoke a shell, start a second graphical application, or load the inspected binary. The scratch probe demonstrates the in-process-library option is workable; no new sidecar protocol is needed. [ASSUMED] (A1) [VERIFIED: P3]

The current worker applies `(Resource::Cpu, 2)`, `(Resource::As, 512 * 1024 * 1024)`, `(Resource::Core, 0)`, `(Resource::Fsize, 0)`, with `Duration::from_secs(5)` wall time and `MAX_OUTPUT: usize = 65_536`. It sets parent-death termination and no-new-privileges, supervises a separate process group, and kills/reaps the owned child during cleanup. Preserve these; GTK rendering is not a reason to increase the **worker's** memory budget. The worker branch must never initialize the renderer. [VERIFIED: src/inspection/worker.rs:23-25,69-92,209-236,247-298]

Collection already has one guard around configuration, system, tool/game and binary work; file inspection remains serial. Keep that lifetime inside the application-worker call. Do not hold a guard while the user reads the completed report. Guard admission is synchronized and may encompass blocking filesystem work; admission deadlines are not cancellation guarantees for a stuck kernel call. [VERIFIED: src/collection/mod.rs:118-175; src/collection/selection.rs:248-274; src/guard/mod.rs:195-209,222-243; docs/phase3.md:206-223]

Host visibility rejects recognized container/Flatpak markers and elevated execution. The exact marker list is `["/.flatpak-info", "/.dockerenv", "/run/.containerenv"]`; the guard reason is `GuardReason::HostVisibility`. **Do not ship a Flatpak/containerized advisor for Phase 1.** Reading a Flatpak-installed game from a host-native advisor is a different, already supported integration. [VERIFIED: src/guard/procfs.rs:34-85; src/collection/discovery.rs:47-56]

The guard's name exclusions include `"gamesetupadvisor" | "gsadvisor"`, while it separately excludes its own PID. Test the new desktop/worker identity, including a hostile lookalike name; do not broaden basename exemptions casually. The proposed normal install is outside game roots, and the successful probe did not need a new exemption. [VERIFIED: src/guard/mod.rs:313-316,348-374; P3]

### First usable delivery: installed, host-native and checkout-independent

Use an explicit **user-local installer** that builds the locked release, installs the desktop binary and both CLI names, places the icon/menu entry, validates it, and provides a matching uninstall operation that never removes registrations or history. No root privileges are necessary for this proposed install layout. This is a selected packaging recommendation within the user's discretion, not a previously approved package format. [ASSUMED] (A5)

Proposed destinations, not existing repository-created runtime paths: executables under `$HOME/.local/bin`; launcher under `$XDG_DATA_HOME/applications/io.github.p1tcode.GameSetupAdvisor.desktop`; icon under `$XDG_DATA_HOME/icons/hicolor/scalable/apps/`. Honor the standard data-home fallback and require valid absolute input paths. The XDG specification permits user executables under `$HOME/.local/bin` and defines data-home handling. [ASSUMED] (A5) [CITED: https://specifications.freedesktop.org/basedir/latest/]

Generate an absolute, correctly escaped Exec target rather than depending on shell PATH. Include `Type=Application`, `Name=GameSetupAdvisor`, `Terminal=false`, an icon identifier and matching application ID; omit file/URL arguments and D-Bus activation unless actually implemented. Desktop Exec is not a shell: do not write `~`, `$HOME`, shell quotes or command substitution into it. Test spaces and literal percent characters in installation prefixes. [ASSUMED] (A5: application identifiers) [CITED: https://specifications.freedesktop.org/desktop-entry/latest-single]

Build command after implementation: `cargo build --locked --release --features desktop --bins`. The installer should preflight distro GTK/Adwaita runtime/development libraries, build tools and desktop-file validation, then copy artifacts; it must not silently install system packages or change desktop settings. Embed application CSS/UI assets so launch has no source-checkout working-directory dependency. Native system-library linkage also avoids relying on a worker's cleared `LD_LIBRARY_PATH`. [ASSUMED] (A5; P3 positively tests the native-library worker path)

For CI, install the official Ubuntu `libgtk-4-dev` and `libadwaita-1-dev` packages and the chosen display-test utilities explicitly. Test the feature floor on the existing `runs-on: ubuntu-24.04` job, not just this newer local machine. A locked source build is a reproducible-input recipe, **not a claim of byte-identical binaries across distros/toolchains**. Do not distribute the local rolling-distro binary as a universal Linux package. [VERIFIED: .github/workflows/ci.yml:11-20] [CITED: https://packages.ubuntu.com/noble/libgtk-4-dev] [CITED: https://packages.ubuntu.com/noble/libadwaita-1-dev] [ASSUMED] (A5: CI/install additions)

## Component Responsibilities and Proposed File Map

All new file/module names below are **proposals**; the planner should preserve the responsibility boundaries even if it adjusts naming. Paths in this table are implementation destinations, not evidence that those files already exist. [ASSUMED] (A1/A2/A5/A6)

| Destination | Status/action | Responsibility / seam |
|---|---|---|
| `Cargo.toml`, `Cargo.lock`, `deny.toml` | Extend after license checkpoint | Optional desktop dependencies/bin, locked resolution, narrowly reviewed exception only |
| `src/bin/gsadvisor_desktop.rs` | New | Earliest worker dispatch, then native application startup |
| `src/inspection/worker.rs`, `src/cli/mod.rs` | Focused change | Factor shared hidden-mode interception without changing worker protocol or CLI grammar |
| `src/collection/progress.rs`, `src/collection/mod.rs` | New/additive change | Typed nonserialized stage callback; old APIs delegate with no-op observer |
| `src/workspace/mod.rs`, `model.rs`, `session.rs` | New, toolkit-independent | Display contracts and pure attempt/selection/previous-result reducer |
| `src/workspace/jobs.rs` | New | Single background operation, private handle ownership, result/token routing, safe shutdown |
| `src/workspace/presentation.rs` | New | Pure structured report → five-group DTO; provenance/gaps/status preserved |
| `src/reports.rs`, `src/collection/presentation.rs` | Narrow extraction if needed | Shared scalar/reason/issue wording; no new evaluator and no text-output changes |
| `src/desktop/mod.rs`, `application.rs`, `library_view.rs`, `workspace_view.rs`, `detail_view.rs`, `theme.rs` | New, desktop feature | Native widgets/actions, layout/focus, StyleManager and main-loop updates |
| `src/desktop/style.css` | New, embedded | Restrained styling within selected GTK/Adwaita API floor |
| `src/lib.rs` | Extend | Export toolkit-independent workspace; feature-gate desktop module |
| `packaging/io.github.p1tcode.GameSetupAdvisor.desktop.in`, `packaging/io.github.p1tcode.GameSetupAdvisor.svg` | New | Installable launcher template and original application icon |
| `scripts/install_desktop.py`, `scripts/check_desktop_install.py` | New | Explicit local install/uninstall and staged-install verification |
| `tests/workspace_contract.rs`, `tests/desktop_gui.rs`, `tests/desktop_worker_contract.rs` | New | Pure state/projection, actual widgets, real installed executable worker dispatch |
| `tests/fixtures/desktop/`, `scripts/check_desktop.py` | New | Synthetic scenario drivers and native-launch smoke tests |
| `scripts/validate.py`, `.github/workflows/ci.yml` | Extend | Compile both configurations; run native tests with a display; fail clearly on missing prerequisites |
| `docs/usage.md`, `docs/development.md`, `docs/decisions.md` | Focused documentation | Installed launch/build/test procedure, toolkit decision and retained limitations |

**Likely planning order:** dependency-policy/environment checkpoint → progress/dispatcher + toolkit-independent state/projection → desktop library/overview/detail/theme → installation + native/worker regression integration. Establish fake-backend and UI fixture seams before wiring production collection. [ASSUMED] (A1/A6)

## Focused Prerequisites, Not a General Refactor

1. **Required:** additive progress API, shared early worker dispatch, and private-handle/display separation. Their absence from the current public analyze signature/CLI-only dispatcher was established by source reads. [VERIFIED: src/collection/mod.rs:109-128; src/cli/mod.rs:27-41]
2. **Required:** dependency-license review and explicit native build/test prerequisites. Scratch compilation succeeding does not satisfy the failed dependency gate. [VERIFIED: P2]
3. **Required:** wording/projection that preserves missing versus unsupported, completed monitoring versus partial coverage, and manual-path-only discovery versus manual fact assessment. Automatic manual selections currently add the source label `"manual_path_only_saved_facts_not_imported"`; do not display saved assertions as automatically collected facts. [VERIFIED: src/collection/mod.rs:197-204; src/collection/presentation.rs:20-28]
4. **Do not expand this phase into storage repair:** manual registration validation and existing permission checks deserve separate targeted work, but desktop discovery uses registration paths rather than importing their saved facts. Keep that separation; add a regression if touching validation. The current validator checks manual environment/features but has no checks for every collection-only optional extension; this is a source-review concern, not a reproduced exploit in this research. [VERIFIED: src/storage.rs:204-255; src/collection/mod.rs:74-93,197-204]
5. **Do not rewrite evaluators, policy locks or snapshot storage:** do not add integration-policy editing, history browsing, knowledge refresh, rule promotion or priority scoring just to fill the screen. Existing policy updates have a create-exclusive lock and fixed stale-lock error; report load failure safely rather than automatically deleting it. [VERIFIED: src/collection/policy.rs:76-88,124-126] [VERIFIED: .planning/ROADMAP.md:35,39-106]

## Don't Hand-Roll

| Problem | Don't build | Use instead / evidence |
|---|---|---|
| Collection/rule decisions | Frontend runner, shell invocations or another rules engine | Existing discover/analyze and structured reports. [VERIFIED: src/collection/mod.rs:40-44,109-128,213-263] |
| PE containment | GUI-thread parsing or generic process pool | Existing descriptor-fed self-worker and guard. [VERIFIED: src/inspection/worker.rs:157-171,209-298] |
| System appearance | Shelling out to desktop settings or a new portal protocol implementation | libadwaita StyleManager. [CITED: https://gtk-rs.org/gtk4-rs/stable/latest/book/libadwaita.html] |
| Accessible navigation | Painted text pretending to be buttons, bespoke tab traversal | GTK widgets/actions/accessibility relationships; adaptive split container. [CITED: https://gtk-rs.org/gtk4-rs/stable/latest/book/accessibility.html] |
| History for failed retries | Auto-saving snapshots or rewriting the previous report | An in-memory, installation-keyed session record. [ASSUMED] (A3; D-08) |
| Serialization/privacy | Dumping Debug/JSON into widgets or regex-redacting raw files | Typed allowlisted projection and existing private-value boundaries. [VERIFIED: src/privacy.rs:23-42; src/collection/model.rs:97-130] |

## Runtime State Inventory

Included because dispatch/presentation factoring touches an existing application. This is **additive desktop integration, not a product rename or stored-data migration**. Personal runtime files, credentials, services and game configurations were not inspected; the following is a source-scoped inventory and proposed no-migration policy. [ASSUMED] (A1)

| Category | Items found / evidence | Action required |
|---|---|---|
| Stored data | Existing create-only registrations, integration policies, snapshots and separate marks. Snapshot save/load retains immutable identity; `profile: GameId::try_from("automatic".to_owned())?` remains unchanged. [VERIFIED: src/storage.rs:51-75; src/collection/policy.rs:89-118; src/snapshots/store.rs:55-104] | No migration, no automatic saves, no deletion on uninstall. Keep old snapshot contract tests. |
| Live service config | No external service changes are proposed or needed by the selected local architecture; no service-account/UI inventory was performed. [ASSUMED] (A1) | No API/dashboard updates; appearance service is read-only platform integration. |
| OS-registered state | New application-menu entry and icon are proposed; existing desktop registrations were not enumerated. [ASSUMED] (A5) | Add only owned entry/icon; test replacement/uninstall; no autostart or system service. |
| Secrets/env vars | Discovery explicitly reads `"HOME"`, `"XDG_CONFIG_HOME"`, `"XDG_DATA_HOME"`; history reads `"XDG_STATE_HOME"`. No names are renamed; credentials were not opened. [VERIFIED: src/collection/discovery.rs:23-44; src/snapshots/store.rs:29-46] | Preserve environment contracts and cleared worker environment; add no secrets. |
| Build artifacts/installed programs | Existing binary declarations are `"gamesetupadvisor"` and `"gsadvisor"`; the desktop target is new. Installed copies were not inventoried. [VERIFIED: Cargo.toml:28-34] | Rebuild/install all intended executables; staged install must not depend on a checkout binary or symlink. |

## Common Pitfalls

1. **“Worker failed” on every PE file after adding the GUI.** `current_exe()` now points to the desktop. Intercept the existing hidden flag before any GTK setup and test the installed binary with empty PATH/display environment. Do not “fix” this by weakening `.env_clear()` or adding arbitrary executable selection. [VERIFIED: src/inspection/worker.rs:157-171; P3]
2. **A responsive spinner over unsafe concurrency.** Moving collection to threads does not authorize several simultaneous assessments or parallel PE inspection. Serialize application jobs; keep the guard and sequential file loop intact. [VERIFIED: src/collection/mod.rs:118-169; src/collection/selection.rs:248-274] [ASSUMED] (A1: application job policy)
3. **A green report based only on completed monitoring.** Automatic status currently falls back to `AnalysisStatus::Partial`; native scope removes Windows setting findings and returns the explicit gap `"native_elf_and_script_inspection"`. Empty settings are not proof that a native setup is fully checked. [VERIFIED: src/collection/mod.rs:169-175,219-225; src/collection/selection.rs:55-64]
4. **Wrong game's previous result.** A late result must carry its attempt token and original full key; mutable current selection cannot be its identity. Test equal titles, rapid selection changes and a failed retry after a partial report. [ASSUMED] (A3)
5. **Privacy leaks through rich labels.** Standard GTK labels should receive plain text, not input-interpolated Pango markup. Keep path/account/launch-command sentinels out of visible text, tooltips, accessibility properties and errors. Public hash/source labels do not authorize showing underlying paths. [ASSUMED] (A6) [VERIFIED: src/privacy.rs:23-42; src/collection/model.rs:97-130]
6. **Copying latest documentation beyond the CI runtime floor.** Newer Sidebar/CSS APIs are not implied by selecting recent Rust bindings. Use the deliberately limited feature set and build on the supported CI runtime. [CITED: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/index.html] [ASSUMED] (A1)
7. **Treating library legitimacy as a green dependency audit.** Both probes compiled; neither initially passed the unchanged license gate. Capture actual audit output and require the scoped approval rather than hiding the error. [VERIFIED: P2/P5]
8. **Tests pass because important scenarios never ran.** The existing collection smoke check returns early on a host-visibility block, printing `PASS discovery/policy persistence and host-visibility fail-closed; live scenarios unavailable`. Record exercised/blocked/unavailable cases separately; a restricted CI host cannot establish live cancellation behavior. [VERIFIED: scripts/check_collection.py:124-130]

## Code Examples

### Call the existing API without CLI text parsing

Existing signatures are quoted in the API table. This small call pattern is the one exercised by P3; production code must handle both error paths without `unwrap`. No new in-repo enum/schema/path literals are introduced here. [VERIFIED: src/collection/mod.rs:40,109; P3]

```rust
let (games, discovery_report) = gamesetupadvisor::collection::discover()?;
// Keep games in the service; present discovery_report's public summaries.
if let Some(game) = games.iter().find(|game| game.key == requested_key) {
    let report = gamesetupadvisor::collection::analyze(game)?;
    // Send this structured report with the original attempt identity to the UI.
}
```

### Preserve hidden worker dispatch before UI initialization

Adapt the existing CLI interception into a reusable helper; the body below preserves its non-Unicode failure handling. `WORKER_FLAG` and `entry` are the exact existing symbols quoted earlier, not a new worker protocol. [VERIFIED: src/cli/mod.rs:27-41; src/inspection/worker.rs:23-28]

```rust
let arguments: Vec<_> = std::env::args_os().skip(1).collect();
if arguments.first().is_some_and(|arg|
    arg == gamesetupadvisor::inspection::worker::WORKER_FLAG
) {
    let Some(worker_arguments) = arguments[1..]
        .iter()
        .map(|arg| arg.to_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
    else {
        std::process::exit(1);
    };
    std::process::exit(
        gamesetupadvisor::inspection::worker::entry(&worker_arguments)
    );
}
// Only now construct the native application and connect UI callbacks.
```

### System / Light / Dark through the toolkit

The APIs below compiled and the override assertions passed in P4. The three setter calls represent separate selections, not an instruction to execute them consecutively at startup. [VERIFIED: P4] [CITED: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/property.StyleManager.color-scheme.html]

```rust
let styles = adw::StyleManager::default();
styles.set_color_scheme(adw::ColorScheme::Default);    // System
styles.set_color_scheme(adw::ColorScheme::ForceLight); // Light
styles.set_color_scheme(adw::ColorScheme::ForceDark);  // Dark
```

### Nonblocking main-loop handoff

This API pattern was tested with a bounded channel and an actual GLib main context in P4. The timer interval is a prototype choice, not a performance guarantee or a new guard polling constant. The production controller must also handle channel disconnection and remove its source when the window closes. [VERIFIED: P4] [ASSUMED] (A1: production lifecycle)

```rust
gtk::glib::timeout_add_local(std::time::Duration::from_millis(10), move || {
    if let Ok(event) = receiver.try_recv() {
        apply_event_on_main_thread(event);
    }
    gtk::glib::ControlFlow::Continue
});
```

## State of the Art

| Avoid / older pattern | Use here | Evidence |
|---|---|---|
| Adwaita Leaflet/Flap as new adaptive layout foundation | NavigationSplitView/OverlaySplitView with breakpoints | Old containers deprecated since 1.4; split views available since 1.4. [CITED: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/index.html] |
| Globally forcing a GTK theme via environment | StyleManager appearance selection | Application appearance and system preference are explicit APIs; environment override is for debugging. [CITED: https://docs.gtk.org/gtk4/running.html] |
| Assuming a toolkit's “System” enum proves Linux preference detection | Positively test the chosen integration on the target | winit explicitly limits theme querying; the tested libadwaita path returned supported/dark under both backends. [CITED: https://docs.rs/winit/0.30.13/winit/window/struct.Window.html#method.theme] [VERIFIED: P4] |
| Treating a desktop UI as a second evaluator | Shared structured core, presentation-only grouping | Required compatibility boundary. [VERIFIED: .planning/ROADMAP.md:108-113] |

## Environment Availability

These are this research session's observations, not guarantees about every user's installation. [VERIFIED: P1–P4]

| Dependency | Required by | Available locally | Version / observation | Fallback / planner action |
|---|---|---|---|---|
| Rust/Cargo | Build and tests | Yes | 1.99.1 / 1.99.1 | Preserve pin |
| Python | Existing scripts and proposed installer | Yes | 3.14.8 | Keep standard-library-only scripts |
| C compiler / pkg-config | Native bindings and existing bundled SQLite | Yes | GCC 16.2.1; pkg-config probes succeeded | Explicit CI prerequisites |
| GTK / libadwaita | Desktop | Yes | 4.24.1 / 1.10.0 | Preflight user host; document distro packages |
| Wayland / X11 | Display backends | Yes | Native GTK initialization succeeded with each forced backend | Test both again with actual UI |
| Desktop settings service | System appearance | Yes | Portal returned dark preference; StyleManager reported support | Light fallback with truthful status and overrides |
| cargo-deny | Dependency gate | Yes | 0.20.2 | One license-policy decision remains blocking for adoption |
| desktop-file-validate / update-desktop-database | Menu install validation | Yes | Commands found | Preflight or explicitly provision in CI |
| D-Bus session utilities | Isolated native tests | Yes | dbus-run-session and gdbus found | Explicit CI installation if absent |
| Xvfb / xvfb-run / Weston | Headless native UI CI | No commands found | Not installed in this session | Local live display is available; provision Xvfb for isolated CI |
| Orca | Screen-reader acceptance | No command found | Not installed in this session | Human verification on a suitable desktop; no screen-reader pass claimed |

**Missing dependencies with no silent fallback:** dependency-license acceptance; a display server for mandatory native GUI tests in headless CI. Do not silently skip those tests. **Available fallback:** live local display instead of Xvfb for development; this does not replace isolated CI coverage. [ASSUMED] (A6)

## Validation Architecture

Nyquist validation is enabled by the invocation. No project config file was present to disable it. This section deliberately separates existing tests, scratch observations and tests that Phase 1 must create. [VERIFIED: required invocation; config read result]

### Test Framework

| Property | Value |
|---|---|
| Existing framework | Rust standard test harness on toolchain 1.99.1; existing JSON-schema/temporary-directory development dependencies. [VERIFIED: Cargo.toml:4-5,24-26] |
| Existing configuration | Alias `test-all = "test --locked --workspace --all-features"`; shared Python gate explicitly invokes tests, build and lifecycle scripts. [VERIFIED: .cargo/config.toml:1-6; scripts/validate.py:44-64] |
| Quick existing command | `cargo test --locked --test cli_contract --test collection_contract --test report_contract --test history_contract` — ran successfully, 12 tests. [VERIFIED: P1] |
| Full existing Rust suite | `cargo test-all` — ran successfully, 123 library tests plus 23 integration tests. [VERIFIED: P1] |
| Complete existing gate | `python3 scripts/validate.py` — configured command, **not run in full during research**. [VERIFIED: CONTRIBUTING.md:8-10; scripts/validate.py:44-64] |
| Proposed native harness | One `harness = false` integration executable initializing GTK once and running ordered scenarios; no dependence on hidden GTK test helpers. [ASSUMED] (A6) |

### Phase Requirements → Test Map

All **NEW** paths/commands are proposed targets to create; none is claimed to exist. Fast commands below should be measured after compilation and kept under the workflow's quick-feedback budget. Native startup/cancellation and full gates run separately when slower. [ASSUMED] (A6)

| Req ID | Behavior | Test type | Automated command / target | Exists? |
|---|---|---|---|---|
| UI-01 | Startup library, duplicate-title installations, selection does not assess, one explicit request | Pure reducer + fake-service integration | `cargo test --locked --test workspace_contract` | NEW `tests/workspace_contract.rs` |
| UI-01 | Actual list row/action wiring; installed launcher independent of checkout/PATH | Native widgets + staged install | `cargo test --locked --features desktop --test desktop_gui`; `python3 scripts/check_desktop_install.py` | NEW targets |
| UI-02 | Group/finding/evidence navigation, retained selection, focusable labeled controls, narrow/wide layout, scrolling | Actual GTK widgets with fake typed reports | `GDK_BACKEND=x11 GTK_A11Y=test GSK_RENDERER=cairo xvfb-run -a dbus-run-session -- cargo test --locked --features desktop --test desktop_gui` | NEW; Xvfb setup needed |
| UI-03 | Every terminal status; empty versus discovery failure; partial opens; retry remains explicit; previous result survives failure/abort | Table-driven reducer + widgets | `cargo test --locked --test workspace_contract`; native harness above | NEW targets |
| CORE-01 | Same captured conclusions, draft status and sources survive projection; both CLI names/text/JSON remain valid | Pure projection + existing binary/schema tests | `cargo test --locked --test workspace_contract --test cli_contract --test collection_contract --test report_contract --test history_contract` | Existing contracts + NEW workspace contract |
| SAFE-01 | Early desktop worker interception with cleared environment; actual PE evidence, limits, child cleanup, no forbidden writes | Real-process integration | `cargo test --locked --features desktop --test desktop_worker_contract`; `python3 scripts/check_desktop.py` | NEW targets |
| SAFE-01 | Existing guard admission, worker failures, no post-abort opens | Existing subsystem + lifecycle | `cargo test --locked --lib guard::`; `cargo test --locked --lib inspection::worker::`; `python3 scripts/check_inspection.py`; `python3 scripts/check_collection.py` | Existing; scripts require freshly built binaries |
| SAFE-02 | Private sentinels absent from display DTO, all widget properties, tooltips/accessibility labels, errors and exports; fact kinds unchanged | Projection + widget/privacy assertions | `cargo test --locked --test workspace_contract`; native harness; existing report/CLI checks | Existing contracts + NEW UI assertions |

Source reads confirmed both CLI executable paths are selected with `env!("CARGO_BIN_EXE_gamesetupadvisor")` and `env!("CARGO_BIN_EXE_gsadvisor")`; tests isolate HOME/config/PATH in child processes. Reuse that pattern for the desktop executable rather than locating an arbitrary installed binary on PATH. [VERIFIED: tests/cli_contract.rs:10-13,44-53]

### Required automated scenarios

The following is the proposed test contract, not existing coverage. [ASSUMED] (A6)

- Fabricate discovery reports for empty, failed, partial discovery, disabled instances, support tools and two equal titles with distinct full keys. Assert no analysis on selection, no implicit title deduplication and no hidden settings-form prerequisite.
- Drive actual widgets with synthetic terminal reports and fake clock/progress events. Assert the five groups remain available, each original gap is reachable, selected finding/scroll context survives detail changes, and key controls remain reachable in narrow and wide layouts.
- Test explicit retry after a target block; visibility failure has different guidance. Test previous completed-monitoring partial report → new aborted/failed attempt, including a selection switch while the original job is active. Assert old report bytes/identity are unchanged and no snapshot storage is called.
- Compare UI-projected assessment/recommendation/review/source fields with the **same** captured report used by the existing evaluator/renderers. Do not demand byte equality between separate live captures' guard timings or invent a UI “confidence” field. Test native scope, unknown/missing values and draft withholding.
- Exercise the real desktop executable's hidden worker mode through production supervision on synthetic PE fixtures. Run without display/Wayland/DBus environment, with empty PATH and unrelated cwd; verify accepted evidence and the original limits, not merely graceful failure. Repeat against the staged installed executable.
- Preserve existing worker-hang/crash/flood/parent-death and guard-startup tests. Extend lifecycle verification for window close/process termination while a worker exists, no later guarded opens, no surviving child group and no new action publication.
- Populate private sentinels in synthetic launcher paths, account fields and unknown values. Inspect all display strings and accessible properties, not just serialized reports. Confirm game/launcher/prefix fixture hashes, modes and timestamps; verify no unexpected files/sidecars appear.
- Ensure GTK initialization/renderer selection does **not** become evidence of the game's selected GPU, Vulkan capabilities or runtime feature use. The GUI's own rendering is not a collector probe.
- Install into an isolated temporary HOME/data prefix (including spaces), validate the desktop entry, launch its resolved executable outside the checkout and test uninstall preserves app-owned registration/history fixtures. Prevent accidental overwrite of unrelated executables/files.

### Native/human checks — mandatory, not replaceable by widget assertions

Run the installed application from its actual menu on the target desktop: keyboard-only library → Assess → group → finding → expanded evidence → Back; ordinary resize and scroll; light/dark/System changes; visible focus and labels; current-versus-previous identity. Exercise Wayland and X11 where available and record unavailable environments honestly. Use Orca/AT-SPI on a suitable machine before claiming screen-reader usability. Screenshots alone do not prove keyboard or focus behavior. [ASSUMED] (A6; operationalizes UI-01/UI-02 and D-09–D-12)

Real CS2/Space Marine 2 assessment and real launcher-startup verification need separate user-authorized runs; **none was performed during research**. Synthetic guard success does not validate every real launcher chain or source recommendation. Keep the existing unverified-chain disclosure. [VERIFIED: .planning/PROJECT.md:60-71; src/collection/mod.rs:191-196]

### Sampling Rate

- **Per task commit:** existing focused contracts plus `cargo test --locked --test workspace_contract` once created; focused new UI/worker target for changes in that layer. [ASSUMED] (A6)
- **Per wave merge:** `cargo test-all`, desktop/native harness with a display, CLI-only `cargo build --locked --no-default-features --bin gamesetupadvisor --bin gsadvisor`, and the relevant lifecycle/install scripts. [ASSUMED] (A6)
- **Phase gate:** complete `python3 scripts/validate.py`, including the newly integrated GUI/install checks and dependency-policy gate, plus recorded native-human acceptance. Do not mark unavailable native/lifecycle cases passed. [ASSUMED] (A6)

### Wave 0 Gaps

- [ ] Resolve the scoped dependency-license checkpoint before adopting the proposed GTK graph. [VERIFIED: P2]
- [ ] Create toolkit-independent fake service, controlled progress/clock and synthetic report factories; do not expose raw paths or general `Host` access to UI code. [ASSUMED] (A6)
- [ ] Create the proposed workspace, native GUI, worker and staged-install test targets listed above. Use one GTK initialization/thread for the native harness. [ASSUMED] (A6)
- [ ] Add native package/display setup to CI. Wrap the all-features test run with a display because the new native harness will require one; keep CLI-only builds independently tested. Fail clearly if a mandatory display test cannot run. [ASSUMED] (A6)
- [ ] Add pass/fail/unavailable summaries to new lifecycle tests; preserve the distinction exposed by existing host-visibility early returns. [VERIFIED: scripts/check_collection.py:124-130] [ASSUMED] (A6)
- [ ] Review old snapshot/schema/golden tests after integration, without regeneration unless an intentional contract change is justified. No such change is recommended for Phase 1. [VERIFIED: tests/collection_contract.rs:5-20; tests/report_contract.rs:7-24] [ASSUMED] (A1)

## Security Domain

Security enforcement was not explicitly disabled; retain the required safety analysis. Use **ASVS 5.0.0** names below, not the old template's 4.x numbering. This is an applicability checklist for a local native tool, **not a web-application compliance claim or a new regulatory requirement**. [CITED: https://github.com/OWASP/ASVS/tree/v5.0.0/5.0/en]

### Applicable ASVS Categories

Proposed application-specific controls, grounded in the existing read-only/guard/privacy requirements. [ASSUMED] (A6)

| ASVS 5 category | Applies? | Standard control for this stack |
|---|---|---|
| V1 Encoding and Sanitization | Yes, analogous local input boundary | Plain-text GTK labels; no raw markup/shell interpolation; safe launcher escaping |
| V2 Validation and Business Logic | Yes | Typed full installation/attempt identities; no concurrent duplicate requests; preserve unknowns and review gates |
| V5 File Handling | Yes | Existing bounded descriptor-relative reads, stable-file checks and data-only PE parsing |
| V6 Authentication / V7 Session Management | No new account/login session | OS user boundary; UI session continuity is not an authentication session |
| V8 Authorization | Local boundary | Guard remains authoritative; UI cannot override stopped-game/visibility admission; no privileged helper |
| V11 Cryptography | Existing integrity use only | Retain existing hashes; do not add custom cryptography or claim hashing hides enumerable identities |
| V13 Configuration / V15 Secure Coding and Architecture | Yes | Locked build, dependency policy, private handles, early worker dispatch, no additional network server |
| V14 Data Protection / V16 Security Logging and Error Handling | Yes | Redacted DTOs, fixed errors, no private logs/telemetry/automatic capture persistence |

ASVS file-handling guidance covers bounded accepted content and safe path construction; data-protection guidance calls for minimizing sensitive exposure. Apply these relevant principles without importing unrelated upload/server/session controls into a native desktop plan. [CITED: https://github.com/OWASP/ASVS/blob/v5.0.0/5.0/en/0x14-V5-File-Handling.md] [CITED: https://github.com/OWASP/ASVS/blob/v5.0.0/5.0/en/0x23-V14-Data-Protection.md]

### Known Threat Patterns for This Integration

| Pattern | STRIDE | Mitigation / verification |
|---|---|---|
| Stale result shown for another installation | Spoofing / Tampering | Full key + generation token in all results; state-transition tests |
| Raw paths, accounts, command lines in labels/errors | Information disclosure | Only allowlisted projection; synthetic sentinels across widget/accessibility properties |
| Crafted launch/config text interpreted as commands or markup | Tampering / Elevation | Existing parser boundary, plain text, no shell execution or automatic URL opening |
| Repeated clicks spawning unbounded jobs | Denial of service | Single active analysis, bounded/coalesced progress, one terminal message |
| GUI initialization in reexecuted worker | Denial of service / boundary failure | Early dispatch, cleared-environment real-worker test, unchanged limits |
| Sandboxed packaging concealing target processes | Boundary bypass / false assurance | Host-native package; fail-closed visibility; no “skip guard” option |
| Draft or interrupted evidence displayed as an action | Tampering / false assurance | Preserve existing action/proposal/status fields and interruption withholding |

These threat-to-control mappings are proposed tests/design safeguards, not claims that an exploit was observed. [ASSUMED] (A6)

## Research Probes and Limits

| ID | What actually ran | Observed result |
|---|---|---|
| P1 | Environment commands, instruction discovery, focused contracts and `cargo test-all` | Pinned Rust available; local GTK/Adwaita headers present; 146 Rust tests passed. Full Python quality gate was not run. [VERIFIED: session tool outputs] |
| P2 | Scratch GTK/libadwaita + current library build; cargo-deny with unchanged repository policy | Build succeeded. Advisories/bans/sources passed; license failed only on the reported LLVM-exception build dependency; duplicate-version warning also recorded. [VERIFIED: scratch build/audit output] |
| P3 | Scratch GTK-linked executable; real discovery + background analyze; actual self-worker; synthetic PE; isolated HOME/XDG and empty PATH | `"status": "partial", "guard": "completed", "reason": null, "binary_count": 1, "issues": [null], "has_evidence": [true], "redaction": true, "unchanged_fixture": true`. This validates the narrow worker path, not a finished UI or installer. [VERIFIED: scratch core-probe output] |
| P4 | Native GTK initialization with forced Wayland and X11; StyleManager lookup; native widget signal/theme/channel test | Both backends printed `supports_color_schemes=true dark=true`; forced light/dark and button-accessibility-role/signal assertions passed. No menu-launch, resizing, screen-reader or full workflow acceptance claimed. [VERIFIED: scratch native-probe outputs] |
| P5 | Scratch egui/eframe + core + dark-light build, headless kittest and policy audit | Build/test succeeded; audit failed on font licenses and D-Bus subcrate maintenance advisories, with a separate scratch-only wildcard issue. [VERIFIED: scratch build/audit output] |

Scratch source and logs remain under the session's temporary investigation area; they are not product modules or phase tests. Relevant reproducible investigation inputs are `/tmp/opencode/gsa-gtk-stack-probe/Cargo.toml`, its `src/main.rs`, and `/tmp/opencode/probe-desktop-core.py`; their creation and use were confined to scratch. [VERIFIED: session patch/build/probe outputs]

## Assumptions Log

`[ASSUMED]` entries denote proposed choices or unverified deployment outcomes, not locked user decisions. The planner should carry them as explicit decisions/checkpoints rather than quietly promoting them to established facts.

| ID | Proposed or unverified claim | Sections | Risk / confirmation required |
|---|---|---|---|
| A1 | Direct Rust integration, one application worker, optional desktop feature, proposed module/bin names and close behavior are the best implementation allocation | Architecture, stack, file map, prerequisites | Planner adopts explicitly; preserve exact existing contracts; license checkpoint must precede dependency adoption |
| A2 | Proposed observer events and coalesced progress handoff adequately represent actual work | Progress | Test insertion points and no-op compatibility; no fabricated progress |
| A3 | Last finalized report per installation plus separate latest attempt provides session continuity | State/projection | Test selection races and partial/abort sequences; no hidden persistence or wrong identity |
| A4 | Adaptive split layout and restrained GTK CSS meet tailored balanced-density requirements; no-preference System uses explained light fallback | UI patterns | UI design/native-human checkpoint; measure actual label/focus/resize behavior |
| A5 | User-local native installer, proposed IDs/paths, embedded assets and runtime preflight are the practical first package | Installation/file map | Planner adopts; staged-install + actual menu test; no universal-distro claim |
| A6 | Proposed tests, security mappings, CI display setup and native acceptance procedures are sufficient Phase 1 verification | Validation/security/environment | Create missing targets; run them; label unavailable cases; do not treat this research as test completion |

## Open Questions

Planning dispositions recorded 2026-11-02 below resolve the implementation route for each question, not its execution prerequisites. Dependency authorization, Ubuntu-floor verification and native acceptance are still pending; no research probe or planning resolution passes those gates.

1. **Dependency-policy approval — blocking dependency adoption, not planning.** The selected stack is legitimate and compiles, but its transitive build license fails the unchanged allowlist. Add `checkpoint:human-verify` for the precise target-lexicon license exception/native dynamic-library boundary, then rerun both repository dependency gates. If rejected, revisit toolkit selection rather than suppress the error. [VERIFIED: P2]
   **RESOLVED (planning route; authorization PENDING):** 01-01-01 prepares the exact-version/native-boundary evidence; blocking-human checkpoint 01-01-02 obtains the authorized disposition. Only explicit approval of both boundaries permits 01-02-01 to adopt the graph and scoped exception, followed by both dependency audits there and in 01-09-01. Rejection stops dependent execution for toolkit-specific replanning. No approval or policy change is recorded by this resolution.
2. **Native acceptance environment.** Local GTK initialization succeeded on Wayland and X11, but isolated headless display tools and Orca were unavailable. Provision CI display support and schedule real keyboard/resize/menu/screen-reader checks; a toolkit smoke probe is insufficient. [VERIFIED: P1/P4]
   **RESOLVED (planning route; provisioning and acceptance PENDING):** 01-02-01 and 01-07-01 enforce native prerequisite checks; 01-09-01 explicitly provisions the CI native/display/GI prerequisites and separates GTK's in-process test backend from isolated AT-SPI exposed-value observations. 01-10-01 prepares the environment/evidence matrix and blocking-human checkpoint 01-10-02 records actual keyboard/resize/menu/Wayland/X11/Orca observations. Missing tools or required automated scenarios fail; unobserved native acceptance remains unavailable/human_needed, not passed by synthetic tests.
3. **Theme preference persistence.** The locked decision requires initial System and an override, but does not explicitly require persistence across restarts. Recommend session-only override for this slice; if persistence is desired, specify a separate tiny application-owned settings store and privacy tests, never serialize workspace reports via generic UI persistence. [VERIFIED: .planning/phases/01-desktop-assessment-workspace/01-CONTEXT.md:30-34] [ASSUMED] (A4)
   **RESOLVED (Phase 1 design choice):** Adopt the approved UI-SPEC's session-only override, reset to System at launch, and no preference/report-store writes. Owning task 01-07-02 implements and tests System/Light/Dark, reset, truthful fallback and high-contrast precedence; 01-08-02 documents the behavior. D-10 supplies the initial-System/override requirement; persistence/reset scope is delegated Phase 1 design, not an additional user-stated decision. Implementation and native appearance acceptance remain pending.
4. **Lowest supported distro/library versions.** The proposed feature floor fits published Ubuntu 24.04 packages and local compilation, but the actual Ubuntu build/native run has not occurred. Make it a CI verification task, not a claimed compatibility result. [CITED: https://packages.ubuntu.com/noble/libgtk-4-dev] [CITED: https://packages.ubuntu.com/noble/libadwaita-1-dev] [ASSUMED] (A5)
   **RESOLVED (planned floor; compatibility verification PENDING):** 01-02-01 adopts GTK >=4.14/libadwaita >=1.5 with direct binding features v4_12/v1_5 only, conditional on 01-01-02 approval. 01-09-01 owns the actual Ubuntu 24.04 build/native gate using official distro packages, including the supported AT-SPI observer path; 01-08-02/01-10-01 document the floor and actual evidence. The newer local probe is not Ubuntu compatibility evidence, and the source-build delivery makes no universal-distro binary claim.

## Sources

### Primary

- Source-of-truth files opened this session: collection orchestration/model/discovery/selection/presentation; shared model/privacy/versions/catalog/reports; advice model/gating; guard/procfs; worker/model; CLI wrappers/dispatch; storage/policy/history; manifest/toolchain/dependency policy; test contracts and validation/CI. Exact line citations and verbatim discrete values accompany findings above. [VERIFIED: cited source reads]
- Context7 `/gtk-rs/gtk4-rs`: threading, main-loop handoff and accessibility; `/websites/gnome_pages_gitlab_gnome_libadwaita_doc_1-latest`: appearance and adaptive navigation. [CITED: https://gtk-rs.org/gtk4-rs/stable/latest/book/] [CITED: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/]
- Context7 `/emilk/egui/0.37.0`, `/iced-rs/iced`: compared stacks, current manifests, native/accessibility/testing capabilities; official winit documentation for the concrete theme limitation. [CITED: https://github.com/emilk/egui/tree/0.37.0] [CITED: https://github.com/iced-rs/iced/tree/0.14.0] [CITED: https://docs.rs/winit/0.30.13/winit/window/struct.Window.html#method.theme]
- Official crates.io version APIs and package-legitimacy seam for named packages; scratch compile/native/worker/audit probes supplied positive compatibility and explicit gate-failure evidence. [VERIFIED: registry/seam/P1–P5 outputs]

### Official standards and platform references

- Desktop Entry Specification **1.5** (2020-04-27), XDG Base Directory **0.8** (2021-05-08): installation/menu semantics. [CITED: https://specifications.freedesktop.org/desktop-entry/latest-single] [CITED: https://specifications.freedesktop.org/basedir/latest/]
- GTK running/overview documentation: backends, test accessibility backend, renderer diagnostics and native licensing. [CITED: https://docs.gtk.org/gtk4/running.html] [CITED: https://docs.gtk.org/gtk4/overview.html]
- Ubuntu Noble package pages: declared native library versions, not a tested deployment. [CITED: https://packages.ubuntu.com/noble/libgtk-4-dev] [CITED: https://packages.ubuntu.com/noble/libadwaita-1-dev]
- OWASP ASVS **5.0.0**, explicit versioned category definitions. [CITED: https://github.com/OWASP/ASVS/tree/v5.0.0/5.0/en]

### Secondary / counterevidence

- Upstream egui issues were used to search against the initially attractive all-Rust option, then checked against current manifests/docs and a real dependency audit; historical issue status alone was not treated as current incompatibility. [CITED: https://github.com/emilk/egui/issues/7681] [CITED: https://github.com/emilk/egui/issues/5221]
- Context7 did not resolve the Rust dark-light library; official repository/docs were used instead. Jina was unavailable; scrape questions fell back to search and direct official fetches. Cached digests were stored from the scratch working directory, not added to project planning state. [VERIFIED: research-provider/tool outputs]

## Metadata

Confidence values were obtained from the GSD seam: Context7 plus an `OK` legitimacy result returned **HIGH** for the selected packages; ordinary Context7 and official-cross-checked web research returned **MEDIUM**; unverified proposals remain **LOW / ASSUMED**. Exact code observations retain source/line provenance rather than being inferred from maps. [VERIFIED: classify-confidence tool outputs]

| Area | Confidence | Reason |
|---|---|---|
| Standard stack | HIGH identity/API; MEDIUM adoption readiness | Official sources, registry/legitimacy checks and successful native compilation; explicit license checkpoint remains |
| Architecture | MEDIUM | Core/worker/thread seam positively exercised; actual application modules and installed lifecycle remain to implement |
| Pitfalls | MEDIUM | Concrete current source boundaries and reproduced policy failures; real desktop usability/launcher behavior not inferred |

**Research date:** 2026-11-02. **Recheck before execution:** crate/advisory/license graph and native API floor. Proposed freshness window: seven days for dependency findings; stable core citations remain valid only while the cited source is unchanged. [ASSUMED] (A1)

Research only: no product/dependency/context/state/roadmap edits, branch changes, phase execution or commit were performed. The orchestrator owns planning-artifact commits. [VERIFIED: session actions and pre-artifact clean git status]
<!-- DATA_c3f8d621_END -->

## Backend research addendum — 2026-11-03 (D-17)

**Authority and limits.** D-17 makes native Wayland preferred and Xvfb exclusively X11 validation infrastructure. This addendum resolves focused API uncertainties through current Context7 and official documentation/source reads, not new builds, application tests, package installation or compositor startup. Completed 01-01 approval/history is unchanged. The orchestrator reports Xvfb 21.1.25-2.1 installed after separate user authorization; retain it. No additional local administrator/package action is authorized. All acceptance below is future work.

### B1 — Safe application selection and actual-backend evidence (01-02/03/07)

- After hidden-worker dispatch, on the startup/main thread and before any GTK/Adwaita/GIO display initialization or application worker creation, call safe `gtk::gdk::set_allowed_backends("wayland,x11")`. Its binding signature is `pub fn set_allowed_backends(backends: &str)`; gdk4 0.11.5 uses `skip_assert_initialized!()`. Do not mutate process-global environment in Rust or add FFI/backend crates. Keep the existing early `args_os` dispatch and all worker limits/environment clearing before this call.
- GDK documents that this list establishes default order, but `GDK_BACKEND` overrides the order within allowed backends. Thus normal launch tries Wayland first and retains X11 fallback; deliberate `GDK_BACKEND=x11`, `wayland` or an ordered list is honored. A strict `wayland` request must fail startup if unavailable, not be retried as X11. Do not rewrite the user's variable, select based on `XDG_SESSION_TYPE`, or force a backend in the installed Exec entry. An X11-only host remains supported, without Xvfb as an application prerequisite.
- After successful initialization, get `gtk::gdk::Display::default() -> Option<Display>` and use `glib::prelude::ObjectExt::type_()` / `glib::Type::name()` to classify the opened object: `GdkWaylandDisplay` → wayland, `GdkX11Display` → x11. These runtime GTypes exist at GTK 4.14.2. Missing/unknown display types fail verification; neither display-name strings nor requested environment values are proof. No added gdk4-wayland/gdk4-x11 dependency is needed.
- Emit one bounded, fixed-vocabulary startup diagnostic `GSA_DISPLAY_BACKEND=wayland` or `GSA_DISPLAY_BACKEND=x11`, computed from that object, plus a safe visible `Display backend: Wayland` / `Display backend: X11` diagnostic (later retained in Appearance). Do not log socket names, paths, bus addresses or raw environment. If default selection falls back to X11, explain that Wayland could not be opened; do not invent the specific cause. An explicit X11 choice is not called a failure/fallback. This is application diagnostics, never evidence about game display/GPU/runtime use.

### B2 — Driver interface, prerequisites and non-vacuous results (01-02 onward)

`check_desktop.py` takes `--backend wayland|x11` (default **wayland**) and, for Wayland, `--wayland-display host|headless` (default **host**). Reject incompatible/unknown arguments. Implement host-Wayland and Xvfb-X11 setup, `--suite tracer` and the reusable widget-launch adapter in 01-02; the `desktop_gui` target is created by 01-07 before `--suite widgets` is invoked. 01-05 adds lifecycle/guard; 01-09 adds headless provisioning, a11y-privacy and isolated clipboard-privacy. `--binary PATH` always launches the supplied production/installed binary without rebuilding or substituting it.

Each backend run is a separate child/process environment. Explicit Wayland runs set child-local `GDK_BACKEND=wayland` and remove DISPLAY/XAUTHORITY; X11 runs set `GDK_BACKEND=x11` and remove WAYLAND_DISPLAY/WAYLAND_SOCKET. Ordinary application startup does neither. A tracer also tests unforced default launch on host Wayland; X11 validation tests explicit X11 and an unforced X11-only environment, plus a strict-Wayland-unavailable negative case. These selection cases supplement, not replace, the required positive discovery → selection → explicit Assess → guarded real self-worker → accepted PE evidence path.

Report requested backend, **actual GDK backend from the launched process**, display scope (`host-wayland`, `headless-wayland`, `xvfb-x11`), binary identity and per-scenario exercised/failed/unavailable counts. Reject missing/mismatched diagnostics, unknown type, zero cases, deadlines or unavailable required positives. Xwayland is X11. Headless Wayland is Wayland protocol coverage, not host-native acceptance. Missing prerequisites fail nonzero and name the selected lane; they never trigger another backend or package installation.

Common native prerequisites: approved GTK/Adwaita, ordinary-user host visibility for real collection, D-Bus session utilities and the GI-capable distro interpreter/Atspi services for external observation. **Only X11 validation requires Xvfb/xvfb-run/xauth. Only the explicit CI headless Wayland lane requires Sway/wlroots, wtype and wl-clipboard, as specified in corrected B5.** Host Wayland needs a reachable compositor socket, not DISPLAY or a local nested compositor. Resolve all tool/interpreter paths before emptying fixture PATH. Build before isolating runtime HOME/XDG; do not change the build tool's HOME.

For the required cargo test-all invocation inside a display/session wrapper, precompile with the real build environment first and preserve explicitly resolved absolute CARGO_HOME/RUSTUP_HOME and build-tool paths if the wrapper supplies a synthetic HOME to test executables. Do not accidentally select a new empty Rust toolchain/cache. These build-only variables are not forwarded to production/installed fixture processes; their synthetic HOME/XDG and empty PATH remain intact. The inspector's env_clear is unchanged.

### B3 — Host Wayland connection is separate from private accessibility (01-02/05/08/09)

For each synthetic run, capture the source Wayland endpoint before replacing XDG_RUNTIME_DIR: an absolute WAYLAND_DISPLAY stays absolute; a relative value (or libwayland's `wayland-0` default) resolves against the original absolute XDG_RUNTIME_DIR. Validate a same-user UNIX socket, then pass **only that absolute socket pathname** as the child's WAYLAND_DISPLAY. libwayland supports absolute names since 1.15. Create fresh mode-0700 runtime and private HOME/config/data/state/cache directories. Never copy/symlink the whole host runtime directory. This is an explicit display connection to the existing compositor, not access to the user's session/accessibility bus or other applications; no desktop-session change is needed.

Automated drivers clear inherited WAYLAND_SOCKET and close inherited descriptors; use a fresh pathname connection rather than reusing an unexplained live connection FD. If only a supplied FD is available with no reachable pathname, fail with instructions to supply a socket endpoint; do not guess or silently switch backend. The product itself retains normal libwayland WAYLAND_SOCKET support. No display FD/address is passed to the restricted inspection child; retain the production env_clear/descriptor-only/close-on-exec boundary and validate it.

Before starting an observer or GTK fixture, clear inherited AT_SPI_BUS_ADDRESS, DBUS_SESSION_BUS_ADDRESS, DBUS_STARTER_ADDRESS/DBUS_STARTER_BUS_TYPE, NO_AT_BRIDGE and GTK_A11Y overrides. Use explicit argv `dbus-run-session -- <resolved-GI-python> <driver-internal-mode>` under the private runtime, no shell. On **that new session only**, call `org.a11y.Bus.GetAddress` at `/org/a11y/bus`, bus name `org.a11y.Bus`, using Gio's session connection; set the returned address in the launched observer/fixture subprocess environments. Import/initialize Atspi only there. Set child-local GTK_A11Y=atspi, GSETTINGS_BACKEND=memory and GSK_RENDERER=cairo; no host accessibility setting changes. Validate ownership/setup before observation and never fall back to a host bus. A module-availability preflight must not enumerate accessibility objects.

Find only the launched fixture PID via `Accessible.get_process_id()` on private-bus application roots, then traverse only that root. Reject unexpected roots without reading their names/descriptions. Keep visited-object tracking, a 10,000-node bound per observation, 15-second startup/state deadlines, 120-second per-scenario process deadlines, and `Atspi.set_timeout(800, 15000)` method/startup bounds; exhaustion fails, never truncates to success. Use supported action interfaces and `Accessible.clear_cache()` between state transitions. No real user app enumeration, input injection into unrelated surfaces, host clipboard access or user-bus observation is permitted. Finally terminate/wait for owned children/bus/display processes only; never terminate the host compositor.

### B4 — Exposed values and display-sensitive privacy stay strong (01-07/09)

GTK_A11Y=test supplies safe in-process role/presence checks, not exposed names/descriptions. The separate GTK_A11Y=atspi observer must read actual `Accessible.get_name()` and `get_description()` values at every existing named state in library/report/retry/failure, including all realized rows/disclosures. Preserve nonempty public Unicode/full-key expectations and exact nonempty C01/C02 descriptions, bounded traversal, per-state counts and both deliberate observer-control name/description leak detections. Run this complete suite on host Wayland and separate Xvfb-X11; CI repeats it on headless Wayland. Synthetic inputs remain invented and the normal projection remains the privacy boundary.

**Genuine display isolation:** clipboard round-trips can interact with a compositor's real selection, so they must never run on the host compositor. Keep `widgets` (all layout/focus/state/safe getters) and `a11y-privacy` (actual exposed values, including leak controls) free of clipboard read/write and external URL activation. In 01-09 place existing selected-text/copy assertions in a separately mandatory `--suite clipboard-privacy`, invoking the Cargo-resolved `desktop_gui --clipboard-privacy` profile on a driver-owned display only. Assert actual selected safe text and clipboard round-trip values, nonempty positives and sentinel absence; GTK test presence checks cannot replace those values. Host local gates run this profile on Xvfb; CI runs it on **both** private headless Wayland and Xvfb. Reject host-display clipboard mode before touching the clipboard. No silent per-case skips: summaries enumerate these separate suites/scopes and the final phase gate requires the CI Wayland clipboard result as well as host Wayland acceptance. A private session bus alone does not isolate a shared compositor clipboard.

For Wayland, a same-process GDK write/read is insufficient even on an owned display: B5 requires independent `wl-copy`/`wl-paste` peers, real keyboard focus/input serials, and byte-exact transfer in both directions. 01-09-01's separate `--wayland-capabilities` harness profile establishes that infrastructure before other headless suites; 01-09-02's `--clipboard-privacy` profile extends it to the complete selected-text/sentinel matrix. Neither profile is reachable in host-display mode; ordinary widgets/a11y modes remain clipboard-free.

### B5 — Input/selection-capable private CI Wayland (01-09; corrected 2026-11-03)

**Correction, not execution evidence.** The earlier plain Weston-headless recipe is withdrawn: a headless display without input does not prove GTK's autohiding-popup or compositor clipboard paths. Weston documents headless as having no input; GTK **4.14.2** `gdkpopup-wayland.c` obtains a default seat for autohiding presentation and uses its last implicit-grab serial; `gdkdisplay.c` can otherwise create a process-local clipboard. Do not repair a missing capability by changing the application's popover, dropping an observation, using GTK_A11Y=test for external checks, or placing Xvfb beneath the Wayland lane. The following is a source-backed implementation prescription whose integrated CI result remains **UNRUN**.

#### B5.1 — Provenance and supported versions

Explicitly provision official Ubuntu Noble **`sway` 1.9-1build2**, **`wtype` 0.4-3** and **`wl-clipboard` 2.2.1-1build1** in the CI code job, with normal distro dependencies including **`libwlroots12t64` 0.17.1-2.1build1**. Record actual installed package versions/origins in CI; a changed upstream version needs a source/capability recheck, not guessed flags. These replace the proposed CI Weston package. No new local packages, source builds, Cargo dependencies or license-policy exceptions. The 01-02 host-Wayland tracer has no dependency on these tools.

| CI utility | Official package / upstream source | Verified boundary |
|---|---|---|
| sway / swaymsg | https://packages.ubuntu.com/noble/sway ; https://github.com/swaywm/sway/tree/1.9 | 1.9-1build2; MIT upstream; private compositor plus IPC, not a replacement product toolkit |
| libwlroots12t64 | https://packages.ubuntu.com/noble/libwlroots12t64 ; https://archive.ubuntu.com/ubuntu/pool/universe/w/wlroots/wlroots_0.17.1.orig.tar.gz | 0.17.1-2.1build1 distro dependency; exact source archive read in memory, no extraction/build/install |
| wtype | https://packages.ubuntu.com/noble/wtype ; https://github.com/atx/wtype/tree/v0.4 | 0.4-3; MIT; uses virtual-keyboard protocol, not uinput or a host input device |
| wl-copy / wl-paste | https://packages.ubuntu.com/noble/wl-clipboard ; https://github.com/bugaevc/wl-clipboard/tree/v2.2.1 | 2.2.1-1build1; upstream COPYING is GPLv3; separate CI executables with distro notices, not linked, bundled or copied into this MIT application |

Sway 1.9 creates `seat0`, implements virtual-keyboard handling and data-control, and attaches a virtual keyboard to its requested seat. Its `seat_update_capabilities` advertises the keyboard bit when that device exists. wlroots 0.17.1 documents `WLR_BACKENDS=headless`, `WLR_HEADLESS_OUTPUTS=1` and `WLR_RENDERER=pixman`; this explicit backend avoids the DRM/libinput session path. `WLR_LIBINPUT_NO_DEVICES` is neither needed nor a seat-creation mechanism. wtype 0.4 creates its virtual keyboard and uploads its keymap **before** executing `-k`/`-s` commands, destroying it on exit: a short completed wtype command alone does not keep a keyboard present.

#### B5.2 — Per-session launch and ownership

In 01-09-01 extend the existing Python launcher, not the product, with this CI-only adapter. For every owned headless session create fresh private HOME/config/data/state/cache and mode-0700 runtime; create a private Sway config with no includes, bar, background command, autostart or host configuration. Its directives are `xwayland disable`, `output HEADLESS-1 mode 1920x1080`, `seat seat0 fallback true`, `seat seat0 attach "*"`, `seat seat0 keyboard_grouping none`, `focus_follows_mouse no` and `for_window [shell="xdg_shell"] floating enable`. Floating windows preserve resize/allocation testing rather than forcing the application full-screen. Retain all three logical sizes and actual 200% text assertions.

Resolve utility paths before runtime isolation. Clear inherited DISPLAY/XAUTHORITY/WAYLAND_DISPLAY/WAYLAND_SOCKET/SWAYSOCK/I3SOCK, WLR_* and XKB_* overrides, bus/accessibility variables and connection FDs. Use the B3 private dbus-run-session/AT-SPI activation, not host session or systemd environment import. Launch resolved `sway --config <owned-config>` with only the three WLR settings above and a new, nonexistent, short absolute `SWAYSOCK` inside the owned runtime. Sway 1.9 honors that IPC path and chooses its Wayland socket from wayland-1..32; discover the unique same-user UNIX Wayland socket **only inside this previously empty runtime**, then pass its absolute path to owned clients. Never discover a host socket or invoke `sway --get-socketpath` against an inherited session. Resolve system D-Bus/GI data through distro paths, not user configuration. No seatd service, DRM/input permissions, X server, nested host display, remote control server or privilege elevation is part of this lane.

Require successful private IPC `swaymsg -s <owned-ipc> -r -t get_outputs` with active HEADLESS-1 at 1920×1080, then launch a keeper `wtype -k F24 -s 900000` **before GTK clients**. Its initial unused F24 occurs with no application window; the final wait retains a valid keymap/virtual keyboard without a held key. The driver owns and terminates it; its eventual natural exit is not normal session completion. Require `get_seats` to contain exactly seat0 with protocol keyboard capability (bit 2) and an attached keyboard in `get_inputs`, and the keeper to remain alive. GDK's logical-device getters alone are insufficient: GTK 4.14.2 creates logical devices even without physical capabilities. Gate failures, compositor/keeper early exit and unexpected seats fail, not skip.

Use 15-second startup/state/IPC deadlines, 120 seconds per capability/scenario process, and a 600-second display-session ceiling (compilation happens outside). Split longer scenario batches into separately preflighted sessions; never renew the ceiling without completing its owned run. Drain bounded subprocess output (1 MiB per helper), fail on exhaustion, and use argv without a shell. Finally stop/reap fixture, wl-copy, wtype and observer children; request exit over owned Sway IPC, then TERM/KILL and wait for owned groups with 5-second grace per step; stop the private bus and remove only owned paths. Retain the process guard/inspection limits. Missing cleanup is failure. No compositor or input process is started by a host-Wayland invocation.

#### B5.3 — Capability preflight, focus and genuine transfer

Create `check_desktop.py --suite wayland-capabilities --backend wayland --wayland-display headless` and the Cargo-resolved **test-only** `desktop_gui --wayland-capabilities` profile in 01-09-01 before headless integration. Reject any other display scope before input/clipboard access. Run this profile with GTK_A11Y=atspi as a separate process at the start of **each** owned headless session; reuse the same compositor/input resources for that session's subsequent suite, not a different untested display. Missing capability verdicts block all its suites, including the cargo test-all wrapper and installed-worker paths. The profile uses safe gtk-rs APIs and the existing fake-backend construction seam: actual production Appearance widgets plus synthetic selectable public text and a test-only async clipboard receiver. No new production flag, GUI framework, private-API binding or unsafe code.

For every new fixture toplevel, match the launched child PID (or the owned desktop_gui descendant during cargo test-all) against private `get_tree` IPC; select its numeric con_id and issue `[con_id=N] focus`. Require seat0's focus to match and GTK/AT-SPI active/focused state. Send `wtype -k F24` to establish a real delivered keyboard serial on **that client**, not on the earlier preflight window. For the harness's headless runs, add a test-only readiness handshake: announce the mapped window and generation, pump the main loop until its safe EventControllerKey actually receives F24, then begin popup assertions; the wrapper handles this for ordinary widgets and cargo test-all too. Recheck focus and send real keys for Appearance activation/dismissal and Ctrl+C. Short input helpers may be kept alive with a bounded trailing `-s 15000` until the observation arrives, then reaped; the keeper remains throughout. Host runs do not use this injection/IPC path. Actual production tracer/installed tests still drive only the real binary via the private AT-SPI observer, focus/input and visible outcomes, without test flags.

The preflight must observe: actual GdkWaylandDisplay; seat/device availability **and** a delivered key; the normal **autohiding** production Appearance popover mapped with System/Light/Dark exposed over private AT-SPI; keyboard choice/dismissal with trigger-focus restoration; and genuine clipboard transfer both ways. Do not manufacture serials. GTK 4.14.2 stores keyboard-event serials and uses them for popup grabs and `wl_data_device.set_selection`; wlroots rejects selection serials never sent to that client. Keyboard-only virtual input suffices at this floor because GDK creates the logical pointer used by its selection code independently of physical pointer capability; still require the live popup/transfer observations, not this source fact as a pass.

Concrete test-only handshake: the owned headless wrapper sets `GSA_TEST_HEADLESS_INPUT=1` for desktop_gui (including its Cargo invocation), never for the production/installed binary. With one visible fixture toplevel per generation, flush `GSA_TEST_WINDOW_READY=` followed by JSON containing numeric `pid` and monotonic `generation`; verify that PID/executable belongs to the launched process tree and maps to exactly one owned con_id. After real F24 receipt the harness flushes matching `GSA_TEST_INPUT_READY=` JSON; stale/mismatched/ambiguous records fail within the state deadline. The EventControllerKey hook observes without consuming native key handling. Neither record alone passes backend, popup, accessible-value or clipboard checks. Host mode leaves this variable unset and does not wait for injected input; no Rust environment mutation or new product flag.

For **external → GTK**, launch owned `wl-copy --foreground --seat seat0 --type text/plain;charset=utf-8` with a fresh nonempty public Unicode payload on stdin; keep it serving while the focused harness asynchronously reads the exact bytes through GDK and verifies remote ownership (`Clipboard::is_local()` false). For **GTK → external**, select actual safe label/evidence text, send native Ctrl+C (`wtype -M ctrl -k c -m ctrl`), and require an independently launched `wl-paste --no-newline --seat seat0 --type text/plain;charset=utf-8` to return exactly that selected nonempty text. Use different fresh payloads in each direction, repeat with a replacement value, and keep the GTK main loop running while it serves the external request. No newline normalization or same-process cache comparison may replace equality. Pass the MIME value as one argv element, never shell syntax. Explicit type avoids xdg-mime/tool inference; `--foreground` prevents an untracked copy daemon.

Capture bounded `WAYLAND_DEBUG=client` output **only from these owned external peers on the isolated display** and require actual `zwlr_data_control_manager_v1` binding and offer/receive traffic, not merely a global announcement; fail rather than accepting wl-clipboard's surface/focus fallback. Observe readiness by bounded successful transfer/expected-value checks, not a fixed delay. Record per-direction byte counts/matches, peer process identity, delivered-input/popup/focus counts and seat capability, with private socket/bus paths omitted. A two-external-client transfer alone, same-process GDK round-trip, zero reads, stale payload, missing seat/input/focus/popover or a fallback local clipboard fails the preflight. 01-09-02 applies these same cross-process assertions to **every** selected-text privacy case; the preflight is not a substitute for that matrix. No host clipboard is read, saved, restored or cleared; both copy-capable profiles are owned-display-only.

#### B5.4 — Shared gate and evidence limits

The shared code/all gate retains its group interface and selects its Wayland display via explicit `GSA_TEST_WAYLAND_DISPLAY=host|headless` (default host); CI sets headless. Always execute separately labeled Wayland and X11 lanes for cargo test-all/native widgets, tracer, guard/lifecycle, a11y-privacy and installed-worker checks; GTK_A11Y=test applies only to the existing in-process tests, never the capability/exposed-value profiles. Pass test-only `GSA_TEST_EXPECT_BACKEND` to desktop_gui, compare with its actual opened type, and reject zero/unknown/mismatched cases. Run CLI-only and dependency gates independently. Local host mode includes X11 isolated clipboard checks and explicitly requires separate headless-CI Wayland clipboard/floor evidence for final acceptance. Missing Sway/wtype/wl-clipboard in explicit headless mode or missing Xvfb in the X11 lane fails that lane, not a separately requested host Wayland suite. No Xvfb is started below the Wayland lane. Each session has private resources and a fresh capability verdict; no shared display/IPC/config/bus between parallel worktrees.

**Evidence status:** Official package identities, tagged source/API paths and documented options above were read on 2026-11-03. No compositor/helper was installed, built or started, and no app/clipboard test was run in this revision. CI must actually demonstrate the full preflight and every original mandatory scenario at GTK 4.14.2/libadwaita 1.5 before compatibility is accepted. Source support is not integrated runtime evidence. Failure requires correcting the fixture or returning a concrete blocker, never weakening coverage, host isolation, D-17 or human acceptance.

### B6 — Installed and host acceptance (01-08/10)

`check_desktop_install.py --suite staged|worker|all` accepts and forwards the same backend/display options (default Wayland/host); staged filesystem checks require no display or Xvfb. Worker/all execute the resolved installed binary's positive native tracer and lifecycle with actual-backend proof, not a checkout build. Run separate Wayland and X11 commands. Installer/runtime preflights must not require dev-only Xvfb, xauth, GI/Atspi, Sway/wlroots, wtype or wl-clipboard just to install/launch/use the application. Explicit headless CI consumption uses B5's owned display and capability gate; the separate preflight harness cannot substitute for the installed binary's worker evidence. Document GDK_BACKEND selection and genuine X11-only fallback. Record installed **host-Wayland** menu/keyboard/resize/appearance acceptance as mandatory even after CI passes; also record separate actual X11/Xwayland compatibility and the existing Orca/menu/quit backstops. Unavailable host Wayland leaves acceptance incomplete. No new appearance discussion or weakening of any held-out truth is implied.

### Evidence register — checked 2026-11-03

| Evidence | Verified fact / limit |
|---|---|
| Context7 `/gnome/gtk`, backend selection and accessibility; `/gtk-rs/gtk4-rs`, backend bindings | GDK_BACKEND ordered selection, compiled-backend requirement, GTK_A11Y modes; binding query alone did not supply the exact setter signature |
| https://docs.gtk.org/gdk4/func.set_allowed_backends.html ; https://docs.gtk.org/gtk4/running.html | Allowed backend order, environment override and required pre-display ordering |
| https://docs.rs/gdk4/0.11.5/gdk4/fn.set_allowed_backends.html ; cached gdk4-0.11.5 `src/auto/functions.rs:48-54`, `src/auto/display.rs:35-40` | Safe pre-init setter and default-display getter; inspection only, no dependency adoption |
| https://docs.rs/glib/0.22.0/glib/object/trait.ObjectExt.html ; https://docs.rs/glib/0.22.0/glib/types/struct.Type.html | Safe object type/name introspection through GTK re-exports |
| Official GTK 4.14.2 `gdk/wayland/gdkdisplay-wayland.c:109`, `gdk/x11/gdkdisplay-x11.c:201` at https://github.com/GNOME/gtk/tree/4.14.2 | Registered GdkWaylandDisplay/GdkX11Display types; read for API evidence, no copied implementation |
| https://wayland.pages.freedesktop.org/wayland.freedesktop.org/docs/html/apb.html (wl_display_connect) | Absolute WAYLAND_DISPLAY since 1.15, relative runtime resolution, WAYLAND_SOCKET FD precedence/ownership |
| https://raw.githubusercontent.com/GNOME/at-spi2-core/main/bus/at-spi-bus-launcher.c (interface/method/object registration) | org.a11y.Bus GetAddress on /org/a11y/bus; private session activation, not host accessibility enumeration |
| https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/ (Accessible.get_process_id/get_name/get_description/clear_cache and set_timeout) | PID scoping, actual UTF-8 values, cache invalidation and bounded method calls |
| https://wayland.pages.freedesktop.org/weston/toc/running-weston.html ; GTK 4.14.2 `gdk/wayland/gdkpopup-wayland.c:994-1008,1363-1399`, `gdk/gdkdisplay.c:1090-1093` | Plain headless/no-input limitation and seat/serial/local-clipboard counterevidence; the previous Weston operational recipe is withdrawn, not retained as an alternative |
| Context7 `/swaywm/sway`, headless/input queries; https://github.com/swaywm/sway/tree/1.9 | Context7 confirmed general input configuration, not the complete headless fixture; exact tagged source/manpages below resolve the missing mechanisms |
| Sway 1.9 `sway/sway.1.scd`, `sway/sway.5.scd`, `sway/sway-input.5.scd:230-284`, `sway/sway-ipc.7.scd`, `swaymsg/swaymsg.1.scd:29-37`, `sway/sway-output.5.scd:27-41`, `sway/config/output.c:246-259` | Config path, xwayland disable, floating/focus criteria, seat fallback/attachment/grouping, raw JSON/explicit IPC socket and query replies; output mode becomes a custom size when the output has no fixed modes |
| Sway 1.9 `sway/input/input-manager.c` (default seat, handle_virtual_keyboard), `sway/input/seat.c:514-519,628-638`; `sway/server.c:269-271,303-308`; `sway/ipc-server.c:99-103` | Seat creation/device attachment, keyboard capability, selection acceptance, data-control manager, generated private Wayland socket and caller-chosen nonexistent IPC socket |
| Noble wlroots 0.17.1 archive above: `docs/env_vars.md:5-12,30-37`, `backend/backend.c:184-196,257-274`, `render/wlr_renderer.c:412-419`, `types/data_device/wlr_data_device.c:144-164`, `types/seat/wlr_seat_keyboard.c:75-82` | Explicit headless/Pixman/output configuration avoids DRM/libinput session; real key delivery generates client serials; selection validates them |
| https://github.com/atx/wtype/blob/v0.4/main.c ; https://github.com/bugaevc/wl-clipboard/blob/v2.2.1/data/wl-clipboard.1 | wtype create/keymap/commands/destroy lifetime and key/modifier/delay syntax; clipboard seat/MIME/foreground/no-newline options and documented fallback limitations |
| wl-clipboard v2.2.1 `src/types/registry.c:82-84,144-164`, `src/types/device-manager.c:122-140`, `src/types/offer.c:26-27,100-104` at https://github.com/bugaevc/wl-clipboard/tree/v2.2.1 | Supported data-control binding is preferred for regular selection and offers use protocol receive; per-peer runtime traces must prove that route rather than assuming the compiled capability |
| https://docs.rs/gdk4/0.11.5/src/gdk4/auto/clipboard.rs.html (lines 42-97) | Safe `is_local` and `read_text_async` bindings available at the approved API floor; inspect returned UTF-8 bytes and preserve the running GLib main context |
| GTK 4.14.2 `gdk/wayland/gdkseat-wayland.c:1439-1443,3732-3760,4297-4302,4368-4384`; `gdk/wayland/gdkdevice-wayland.c:602-612`; `gdk/wayland/gdkclipboard-wayland.c:175-206` | Keyboard serial tracked; logical pointer independent of physical pointer; seat-associated clipboard and native set_selection serial path. Read for API reasoning only, no copied implementation |
| Sway 1.9 LICENSE; wtype v0.4 LICENSE; wl-clipboard v2.2.1 COPYING; four official Noble package pages in B5.1 | Official source/package provenance and separate CI executable licensing; not a Cargo allowlist expansion or approval to bundle tools |

**Supersession and coverage:** B1–B6 replace prior generic/X11-only display setup in the earlier validation table, environment recommendations and planning dispositions. They do not revise historical P1–P5 observations or 01-01 authorizations. 01-VALIDATION and incomplete plans now own the concrete commands. Later CI repeats the tracer's unforced/strict Wayland cases on its explicitly owned headless display and labels them headless; only the first 01-02 tracer and installed host acceptance require host scope. All original six requirements, D-01..D-16, 72 explicit UI truths, four scalar backstops, 12 edge criteria and 12 descriptor-less prohibitions remain; D-17 adds backend fidelity, not a scope substitution. Actual host/CI tests and native acceptance remain unexecuted.
