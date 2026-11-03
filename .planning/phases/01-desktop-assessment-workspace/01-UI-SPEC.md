---
phase: "01"
slug: "desktop-assessment-workspace"
status: approved
shadcn_initialized: false
preset: none
created: "2026-11-02"
reviewed_at: "2026-11-02T15:29:04.447Z"
---

# Phase 01 — UI Design Contract

**Desktop Assessment Workspace**

Native Linux visual and interaction contract for UI-01, UI-02, UI-03, CORE-01, SAFE-01 and SAFE-02. Independent design review approved this contract; implementation remains pending. This contract presents existing assessment data; it does not establish recommendation approval or whole-setup assessment completeness.

## Authority and Scope

- Preserve D-01–D-16 and the 2026-11-03 backend clarification D-17 in `01-CONTEXT.md`. The toolkit recommendation comes from `01-RESEARCH.md`, not an earlier user toolkit selection. Visual details below are decisions made within the expressly delegated discretion in auto mode; no new appearance questions are required. The operational backend amendment below does not revise the 72 explicit UI truths or four backstops.
- Use structured Rust results, never parsed CLI text or a frontend evaluator. Keep both CLI entry points and their existing text/JSON semantics intact.
- **Conditional adoption prerequisite:** GTK dependencies must not enter the project until the research checkpoint concerning `target-lexicon` **0.13.5**, licensed `Apache-2.0 WITH LLVM-exception`, is resolved by the authorized human reviewer. Preserve `cargo-deny`; do not relabel the license or broaden the allowlist. The native dynamic-library licensing boundary also requires the research checkpoint. Writing this contract does not approve either. If adoption is rejected, revise toolkit-specific details before implementation, retaining the interaction contract.
- No knowledge inventory, new evaluator, priority engine, report filtering suite, draft-preview switch, batch assessment, automatic settings changes, persistent desktop report history, telemetry or automatic source fetching in this phase. Current-session report continuity is included. Appearance changes affect this application only.

| Locked decision | Binding implementation surface |
|---|---|
| D-01 | Compact setup summary, five groups and visible limits; progressive detail |
| D-02 | Game settings; Launcher; Runner / compatibility; Graphics components; System / display |
| D-03 | Grouped findings beside selected detail at normal desktop widths; selection and scroll restoration |
| D-04 | Explanation, setting/value/origin/uncertainty first; expandable sources, version checks and diagnostics |
| D-05 | Actual named stages and monotonic elapsed time; no invented progress |
| D-06 | Usable partial reports open directly with a persistent Partial result banner |
| D-07 | Reason-specific block guidance and explicit Retry; no automatic retry or exit watcher |
| D-08 | Previous finalized report and latest failed/aborted attempt remain separate, installation-keyed session records |
| D-09 | Restrained, tailored evidence workspace rather than a settings application or terminal transcript |
| D-10 | Initial System appearance with System, Light and Dark overrides |
| D-11 | Balanced row density, generous reading space and progressive technical detail |
| D-12 | Host-native local installation and application-menu launch; CLI remains separate |
| D-13 | Launch into the game library and run existing supported discovery |
| D-14 | One unified installation list, not launcher tabs or sections |
| D-15 | Separate entries and full identity for independently discovered installations |
| D-16 | Selection prepares a workspace; only explicit Assess starts assessment |
| D-17 | Native Wayland preferred; actual-backend proof and explicit Wayland acceptance; Xvfb only for separately labeled X11 validation |

## Design System

| Property | Value |
|---|---|
| Tool | Manual native GTK/libadwaita design contract; conditional dependency adoption |
| Preset | Not applicable; no shadcn, React, browser frontend or CSS framework |
| Component library | Proposed `gtk4` 0.11.5 as `gtk`, and `libadwaita` 0.9.2 as `adw`; direct Rust-library integration |
| API floor | Direct GTK APIs through `v4_12`, libadwaita through `v1_5`; research deployment baseline GTK 4.14 / libadwaita 1.5 |
| Icon library | Native symbolic icon theme through `gtk::Image`; text labels carry meaning if an icon is unavailable |
| Font | Desktop sans-serif family for prose/headings; desktop monospace family for public identifiers and technical values; no downloaded or bundled fonts |
| Theme integration | `adw::StyleManager`; app-scoped CSS providers for light/dark; high-contrast native styling takes precedence |
| Assets | No game artwork, remote assets, hero images, gradients or decorative charts. Implementation supplies an original small app icon and installed launcher; no image generation is required by this contract |

**Existing-state inspection, 2026-11-02:** repository `Cargo.toml` and `Cargo.lock` contain no desktop toolkit; no `components.json`, web package manifest, Tailwind config, GTK UI definition or application CSS was found. Neither project skill directory nor a root `AGENTS.md` exists. The agent-skills bootstrap returned no additional skills. `frontend-design` informed the direction below. The shadcn initialization gate is **not applicable to this native Rust project**; do not run npm initialization.

### Visual direction: an evidence desk

The audience is a Linux player trying to understand one installation without changing it. The screen's job is to connect a finding to what is actually known. Use cool slate surfaces, ink-blue selection, readable sans-serif prose and restrained monospace facts.

The signature element is a **five-area coverage rail**: every setup-group heading pairs its name with a plain-language evidence/limit label, with the selected finding aligned to a quieter detail pane. These are real setup areas, not ranked stages or decorative numbered steps. This makes missing coverage prominent without turning the report into warning-colored wallpaper. Reserve rounded containers for the summary, outcome and detail surfaces; finding rows use separators, not a stack of dashboard cards. No score ring, optimization meter, green completion hero or game-cover grid.

## Component Inventory

Enumerated by `rg -l '@extends.*\bWidget\b|pub struct Widget\(' "$HOME"/.cargo/registry/src/*/gtk4-0.11.5/src/auto/*.rs | wc -l` — 104 components — gtk4@0.11.5 — 2026-11-02.

Enumerated by `rg -l '@extends.*\bWidget\b|pub struct Widget\(' "$HOME"/.cargo/registry/src/*/libadwaita-0.9.2/src/auto/*.rs | wc -l` — 62 components — libadwaita@0.9.2 — 2026-11-02.

**Provenance scope:** these are widget wrappers in locally cached candidate packages, **not installed application components or dependencies already adopted by this repository**. Versions were read from each cached package's `[package].version`, not a dependency range. Counts include abstract, deprecated and newer feature-gated wrappers; they do not imply that every wrapper is usable at the chosen API floor. No application-local widget files exist yet. Local native versions, separately checked with `pkg-config --modversion gtk4 libadwaita-1`, are 4.24.1 and 1.10.0; those are not the deployment minimums.

Independent export-to-file cross-check returned the same **104 + 62 = 166** widget types. No mismatch was observed. Re-run the export/version check with:

```sh
python3 -c 'import os,pathlib,re,tomllib; root=pathlib.Path(os.environ.get("CARGO_HOME",str(pathlib.Path.home()/".cargo")))/"registry/src"; specs=[("gtk4","0.11.5"),("libadwaita","0.9.2")]; pattern=r"@extends[^;]*\bWidget\b|pub struct Widget\("; total=0
for name,version in specs:
 p=next(root.glob("*/"+name+"-"+version)); pkg=tomllib.loads((p/"Cargo.toml").read_text())["package"]; exports=re.findall(r"pub use self::(\w+)::(\w+);",(p/"src/auto/mod.rs").read_text()); widgets={symbol for module,symbol in exports if re.search(pattern,(p/"src/auto"/(module+".rs")).read_text())}; total+=len(widgets); print(pkg["name"]+"@"+pkg["version"],len(widgets)); print(", ".join(sorted(widgets)))
print("TOTAL",total)'
```

This table is a **non-exhaustive set of verified available building blocks**, not a closed allowlist. Check the export and its individual API version before using another component. Do not adopt newer `AdwSidebar`, `AdwMultiLayoutView`, `AdwToggleGroup` or CSS-variable examples merely because current documentation lists them.

| Component | Rust import path | Phase use |
|---|---|---|
| Application window, header and toolbars | `adw::ApplicationWindow`, `adw::HeaderBar`, `adw::ToolbarView` | Native window, stable actions and meaningful navigation titles |
| Page navigation | `adw::NavigationView`, `adw::NavigationPage` | Library → prepared workspace; native Back semantics |
| Adaptive report split | `adw::NavigationSplitView`, `adw::Breakpoint` | Findings/detail beside each other; collapsed navigation at narrow widths; available since 1.4 |
| Installation list | `gtk::ListView` | Unified list; pair with `gtk::SingleSelection` and `gtk::SignalListItemFactory` |
| Grouped finding rows | `gtk::ListBox`, `gtk::ListBoxRow` | Stable group headers and activatable findings/gaps; no priority ranking |
| Reading/layout primitives | `gtk::Label`, `gtk::Box`, `gtk::Grid`, `gtk::ScrolledWindow`, `gtk::Separator` | Plain-text, wrapped/selectable evidence, independent scrolling |
| Technical disclosures | `gtk::Expander` | Sources, version checks and collection diagnostics |
| Controls and appearance popover | `gtk::Button`, `gtk::MenuButton`, `gtk::Popover`, `gtk::CheckButton` | Native actions and mutually exclusive System/Light/Dark choices |
| Busy and status presentation | `gtk::Spinner`, `gtk::Image`, labeled `gtk::Box` composition | Actual work indicator and persistent, wrapping outcome banners |
| Quit confirmation | `adw::AlertDialog` | Explicit quit during an active attempt; available since 1.5 |
| Appearance service, not a widget | `adw::StyleManager` | System preference, forced Light/Dark and high-contrast observation |

## Spacing Scale

Values are GTK logical pixels, not device pixels. Use the 8-point family with the 4px half-step. All application spacing is a multiple of 4.

| Token | Value | Usage |
|---|---|---|
| xs | 4px | Closely related label/value separation; status icon/text gap |
| sm | 8px | Row vertical padding; related controls; compact metadata gaps |
| md | 16px | Row horizontal padding; compact-window panel padding; fact-block separation |
| lg | 24px | Normal panel padding; setup-group separation |
| xl | 32px | Summary-to-report separation; distinct reading regions |
| 2xl | 48px | Empty-state inset where space permits |
| 3xl | 64px | Maximum spacious empty-state inset, never mandatory in a small window |

Geometry exceptions, not extra spacing tokens: **44 × 44px minimum action hit area**, 72px minimum library row, 64px minimum finding row, all allowed to grow for text; 16px symbolic icons, 24px status illustrations; 8px panel corner radius; 1px separators; 2px focus outline with 2px separation. Never impose a fixed row height or shrink text to meet these minima. Native titlebar/window-control geometry remains toolkit-managed.

## Typography

Exactly **four application text sizes** and **two weights: 400 and 600**. Values below are nominal at 100% text scale and 96dpi; they must scale with the desktop's text/DPI accessibility settings. The native window decoration may use its platform font.

| Role | Size | Weight | Line height |
|---|---|---|---|
| Body, explanations, finding titles | 16px | 400 | 1.5 |
| Label, metadata, technical values | 14px | 400; 600 for control labels/status emphasis | 1.5 |
| Heading, setup-group/detail headings | 20px | 600 | 1.2 |
| Display, selected installation or library title | 28px | 600 | 1.2 |

- Use the desktop sans-serif face throughout prose and headings. Public installation keys, hashes, setting identifiers and scalar values use the desktop monospace face at the existing 14px role, not a fifth size. This distinction encodes data, not visual ornament.
- GTK CSS supports `line-height` at this API floor. Nominal sizes can be expressed as 10.5pt, 12pt, 15pt and 21pt respectively; retain GTK DPI/text scaling rather than forcing `-gtk-dpi` or a fixed device-pixel raster size. Validate the actual 200% text setting, not just display scaling.
- Use sentence case; no all-caps section eyebrows or letter-spaced status labels. Avoid additional library title/caption classes that silently add other sizes or weights.
- Explanation paragraphs have a comfortable maximum reading width of approximately 72 characters. Long evidence, URLs and identifiers wrap by word/character without requiring horizontal window scrolling. Visible key facts, uncertainty and recovery instructions are never ellipsized.

## Color

The 60/30/10 split is an approximate visual-area hierarchy, **not a quota to fill with saturated pixels**. Accent is capped at roughly 10%; empty and busy screens normally use less. Both modes retain the same roles.

| Role | Light | Dark | Usage |
|---|---|---|---|
| Dominant (60%) | `#F3F5F6` | `#192127` | Window canvas and primary reading surface |
| Secondary (30%) | `#E5EBEE` | `#263139` | Setup summary, detail plane, neutral status surfaces |
| Accent (up to 10%) | `#245C7A` | `#8EC7E5` | Active Assess/Retry emphasis, selected-row marker, keyboard focus and explicit citation links only |
| Destructive | `#A82D3D` | `#FFB1B8` | Quit-and-discard-active-attempt confirmation only; not ordinary failed-report labels |
| Primary text | `#22313B` | `#E8EEF2` | Headings and body |
| Secondary text | `#52616B` | `#B0BEC7` | Readable metadata and limits; never low-opacity essential copy |
| Selected-row tint | `#DCEAF1` | `#304653` | Selection background, accompanied by marker and native selected state |
| Structural separator | `#CCD6DD` | `#43535F` | Nonessential panel/row separation; not the sole control boundary |

Accent reserved for: **the enabled primary Assess or Retry button; selected installation/finding marker; keyboard focus ring; explicit source citation link**. Ordinary navigation, expanders, stage spinners, status text and all setup headings stay neutral. Do not color every interactive element or classify evidence using red/green alone. No green all-clear state exists in this contract. Partial, Blocked, Aborted and Failed each have explicit text and an appropriate neutral symbolic icon.

Primary button text is white in Light and `#192127` in Dark. Contrast calculations on the declared pairs yielded 7.27:1 and 8.89:1 respectively; primary canvas text exceeds 12:1, secondary text on secondary surfaces exceeds 5:1. Actual rendered text must meet 4.5:1 and meaningful focus/control boundaries 3:1. Decorative separators are not controls. Use native disabled styling plus visible reason text; do not rely on a tooltip available only by hovering an insensitive button.

Use app-scoped GTK CSS and `@define-color`/separate providers compatible with GTK 4.14. Do not require CSS custom properties (GTK 4.16+) or media queries (GTK 4.20+). Observe StyleManager changes to choose providers. In high contrast, suppress application palette overrides and retain native high-contrast colors, outlines and selection treatment; labels and layout remain unchanged. Do not use `GTK_THEME` as a preference mechanism.

## Layout and Named Surfaces

Default window: **1200 × 800 logical pixels**; minimum supported window: **480 × 480 logical pixels**. Constrain the initial size to the available work area. Breakpoint widths use libadwaita **sp**, so increased text size triggers adaptation earlier. Header actions stay reachable; all reading content can scroll vertically.

| Stable surface ID | Contract |
|---|---|
| `library` | Startup page with one unified, vertically scrolling installation list; heading, count, Refresh library and Appearance controls. List content is at most 960sp wide and left-aligned within its centered region |
| `library-coverage` | Discovery gaps, integration detection/policy labels and excluded-support-tool count. Secondary to the list, but reachable even with zero games; this is not an integration-policy editor |
| `workspace-header` | Library navigation, selected installation identity, explicit Assess/Retry action and Appearance. Installation identity belongs to the selected workspace, never to a mutable job label |
| `attempt-status` | Latest attempt's owner, stage/elapsed time or terminal outcome, independent of the report being read. Visible on Library as well when a job is active; View attempt returns to its owner |
| `report-summary` | Report identity, report status, guard status, Partial result banner when applicable, and short limits disclosure; no performance metrics or success percentage |
| `setup-groups` | Five named groups in the locked order; findings, collected evidence and known gaps remain reachable. Finding counts are not check-completion counts |
| `finding-detail` | Selected item heading, explanation, key facts and uncertainty, followed by Sources, Version checks and Collection diagnostics disclosures |
| `attempt-evidence` | Optional safely retained facts from the latest blocked/aborted/failed attempt, visibly identified as that attempt and never merged with the previous report |
| `appearance` | System, Light, Dark radio choices and current support/fallback explanation; no general settings screen |
| `quit-confirmation` | Modal confirmation only while work is active, with Keep assessing as the safe default |

### Normal-width report

```text
Library        Selected installation                         Assess  Appearance
               launcher · installation type · public key
Latest attempt: owner / stage / elapsed, or separate terminal outcome
Report identity · Partial result · Guard: Monitoring completed
┌─────────────────────────────────┬─────────────────────────────────────────┐
│ Game settings          gaps     │ Selected finding                        │
│   finding / evidence rows       │ Short explanation                       │
│ Launcher               gaps     │ Setting · value · origin · evidence kind│
│ Runner / compatibility          │ Uncertainty / missing prerequisite      │
│ Graphics components             │ ▸ Sources                               │
│ System / display                │ ▸ Version checks                        │
│ Report-wide limits              │ ▸ Collection diagnostics                │
└─────────────────────────────────┴─────────────────────────────────────────┘
```

- **Above 960sp:** `AdwNavigationSplitView` keeps groups and detail side by side. Group pane uses 40% of split width, minimum 360sp and maximum 480sp. Both panes have independent vertical scrolling. Select a finding without reconstructing the group list or resetting either selection or list scroll.
- **At or below 960sp:** collapse the split into a group page and a detail page with a visible **Back to overview** action. Opening an item goes to detail; Back restores that item and its scroll position. This is the delegated small-window adaptation of D-03, not removal of overview context at normal widths.
- **At or below 640sp:** use 16px panel padding, place the full installation identity below the header action row and stack fact labels over values. Long titles, status explanations and button-adjacent labels wrap. Only the action/header region is pinned; tall summaries/outcome text scroll rather than consuming the entire short window.
- On resize, retain the focused item, selected report/attempt, expanded disclosures and scroll anchors. If focus is in detail when collapsing, keep detail visible; otherwise show groups. Expanding restores both panes without selecting a new item. A native split is sufficient; a manually draggable divider is not required.
- At zero findings, the five group headings and their honest evidence/coverage messages still render. At one finding, render one row without a carousel or artificial filler. At many findings, scroll the complete list; do not introduce pagination, filtering or a summary limit that omits existing findings.

### Library and prepared workspace

- Initially no installation is selected, even when discovery returns only one. Up/Down moves list focus; single click, Enter or Space activates the row and opens its prepared workspace. None of these starts assessment.
- Sort by sanitized display title, launcher/installation type, then full public key for deterministic ties. Do not deduplicate by title or store ID. Each row shows the title, launcher, installation type and disambiguating public key. Keys may wrap, but the distinguishing suffix must not be silently hidden. Native/Flatpak describes the discovered integration, not permission to sandbox the advisor.
- Keep the opaque **full existing key** for all selection and session operations. Never substitute an abbreviated displayed key, row index or title as identity. Tooltips/accessibility use the same safe labels; private locations are never a disambiguator.
- The prepared workspace shows the selected identity, read-only workflow explanation and enabled **Assess**. It has no mandatory settings form and no fake empty successful report. Library returns to the prior focused row/scroll location.
- Refresh library is explicit. Preserve the prior list during refresh, mark it as refreshing, and reconcile results by full key. A failed refresh keeps the previous list with stale-discovery wording. If an installation disappears, its in-session report remains readable but Assess/Retry becomes insensitive until that key is rediscovered; never substitute another installation with the same title.
- Steam support tools are not game rows. Show the exclusion count in discovery coverage and retain original discovery gaps/policy exclusions. Discovery failure is not an empty library or evidence that no games are installed.

## Report and Evidence Contract

### Five-group projection

| Group | Existing data assigned here |
|---|---|
| Game settings | Game declarations, saved game-feature facts and associated findings/limits |
| Launcher | Launcher identity, launch-chain declarations, wrapper/tool declarations, launcher and Tools gaps |
| Runner / compatibility | Selected runner, declared platform/runtime, compatibility facts, Proton setting findings and runner/prefix gaps |
| Graphics components | Graphics-component/VKD3D/NVAPI findings, binary evidence, component identity and runtime-use limits |
| System / display | Collected system/session/GPU/display facts and their gaps; do not invent uncollected display/runtime properties |

Use explicit presentation mappings by existing typed identity, not inference from natural-language titles. Assign every original gap to one visible owning group or **Report-wide limits**; cross-links may appear elsewhere without double-counting it. Preserve its original area/source/issue in sanitized diagnostics. Discovery and unknown/unmapped source categories remain visible in Report-wide limits. This fallback is not a sixth setup area or a new core coverage enum.

Group headings distinguish **findings**, **available evidence** and **recorded gaps**. A declaration is not a recommendation. Use existing report order within each kind; do not add severity/priority sorting. Groups with no assessment findings say so even if facts exist. The gap list has no total-check denominator: never render percent covered, X/Y checks passed, or infer complete coverage from an empty gap list. Include the static scope disclosure in the copy table.

### Detail hierarchy and identity

1. Finding title and exact existing assessment/review label; use a neutral evidence title for a fact-only row.
2. Short explanation from existing rationale or the exact matching rule description. Missing explanatory content receives the documented fallback, not generated gameplay advice.
3. Key facts: affected setting/component, available value, origin, evidence kind, relevant reported version and uncertainty. Render absent fields explicitly; do not infer defaults or runtime use.
4. Collapsed **Sources**, **Version checks**, **Collection diagnostics** disclosures. Expansion is local and performs no host collection or network fetch. Preserve expansion/scroll state by report and item identity. Each disclosure shows an explicit unavailable message when empty, rather than disappearing and implying verification.

Finding identity includes the installation key, report/attempt token and original rule ID/version or stable typed evidence identity. Multiple rules for one setting remain separate findings. Display returned source/review metadata exactly in meaning: `SourceVerified` is **Rule review: source verified**, not approval of every cited source or of the entire setup. Ordinary advice remains unpreviewed; show **Draft — no published action** for draft status and never promote `proposed_action` into instructions. Existing published actions, if actually returned and permitted by the core, are read-only text, not Apply buttons. Interrupted attempts publish no actions.

Evidence retains all axes: **Included**, **Configured**, **Historically observed**, and origin such as **Manual assertion**, **Launch options**, **Launcher configuration**, **System detection** or **Binary inspection**. Manual registration does not import saved assertions into automatic evidence. An unset optional value reads **Unspecified — no value collected**; `SettingValue::Unknown` reads **Unknown — unsupported value**. Neither means false, default, unsupported assessment or no issue. GUI renderer/device selection is never game runtime GPU evidence.

Sources show safe citation title, public URL/identifier, revision/date and the review data actually present. Allow only approved public citation URLs through a user-activated native link; never auto-open URLs, derive links from private paths, fetch previews or interpret source text as markup. Citation reading is optional detail, not the primary browser-only workflow. All other text is plain text, with selectable safe evidence and no input-interpolated Pango markup.

## Attempt, Continuity and Control Contract

Keep these independent: **discovery state; active attempt lifecycle; returned report status; guard state/reason; evidence availability; per-rule review/action status**. A finished worker is not a successful assessment; completed monitoring is not complete coverage; a usable Partial result is not approved advice.

### Real progress

Use one serialized background operation. UI interaction stays responsive. Only actual work notifications advance the label:

| Work boundary | Visible label |
|---|---|
| Discovery begins | Discovering games… |
| Selected root/identity revalidation begins | Checking installation… |
| Guard preflight begins | Checking game… |
| Guard admits collection and collector begins | Collecting evidence… |
| Guard has finished and existing evaluation begins | Assessing results… |

These are proposed presentation events, not new serialized domain states. Until a real event arrives, use **Starting assessment…**; do not advance a stage on a timer. Never show Collecting evidence for a preflight block. Render one spinner plus **Elapsed 00:07**, using monotonic elapsed time, updated no more than once per second and frozen on terminal delivery. Use hours when needed. Do not announce each tick to a screen reader. No percentage, ETA, fixed-duration progress animation, checklist of invented passed checks or default activity feed.

### State transitions

| State/input | Required presentation and recovery |
|---|---|
| Startup/refresh pending | `library` busy state, real discovery stage; no zero-game claim before terminal delivery |
| Discovery empty | Empty library and discovery coverage; Refresh library; no automatic Assess or settings-entry requirement |
| Discovery failed | Safe discovery error; Refresh library; retain prior discovered list when one exists |
| Prepared selection | Selected identity, read-only explanation and explicit Assess; no collection yet |
| Active assessment | Attempt owner + stage + elapsed; prior report, if any, stays readable as Previous result |
| `Partial` with completed monitoring | Open usable report immediately with Partial result banner and group gaps; store as last finalized report, without claiming complete coverage |
| `Completed` with completed monitoring | Show returned completed status neutrally as Assessment finished; preserve all limits/review distinctions. Do not synthesize this status from the current collector's ordinary Partial result |
| `Blocked` | Separate attempt outcome, typed reason and explicit recovery; Retry only on user action, no game-exit polling/retry |
| `Aborted` | Separate interrupted-attempt outcome; withhold its advice; retain safely returned evidence and previous report independently |
| `Failed` or service failure | Separate failure outcome, safe recovery; retained evidence only if actually returned; no raw error/panic payload |
| Unexpected report/guard combination | Display both returned statuses and safe diagnostic context; do not promote it to last finalized report or infer success |

### In-session result continuity

- Maintain the last finalized report per full installation key, plus that installation's latest attempt outcome. Eligibility for last finalized report requires a usable `Partial` or `Completed` envelope **and** completed monitoring. Failure/abort/block never overwrites that record.
- Each attempt has an immutable token, full owner key and local start time. Label records with **Attempt N · Started HH:MM:SS · Duration mm:ss**, plus game title, launcher/type and public key. These are application-session metadata, not invented collection timestamps or changes to the serialized report. Show **This session only**.
- When retrying, the previous report remains labeled **Previous result — Attempt N**. The new attempt's progress/outcome has its own identity above it. On failure/abort, keep the prior report visible by default; **View attempt evidence** opens only the new attempt's retained evidence. **View previous result** returns to the old report. If there is no retained evidence, show the explicit no-report copy instead of an empty report-shaped success view.
- No previous report for the current key means no Previous result action; never borrow one from another title-matched installation. If no prior report exists and an interrupted attempt retains evidence, show it directly with the interrupted-attempt label and withholding notice.
- If a finalized new result arrives while the user is viewing that attempt's progress, open its overview directly. If they are reading previous evidence or another installation, preserve their place and expose **View new result** for the originating key instead. Never steal focus or relabel a late result using the current selection.
- A new finalized report may replace the session's previous finalized slot for that installation. This is continuity, not a browsable attempt archive. Closing the application clears the map; no automatic snapshots/history writes, saves, compare view or restoration across launches.

### Action sensitivity

| Action | Idle, valid selection | Assessment or discovery active | Recovery restriction |
|---|---|---|---|
| Assess / Retry | Enabled as applicable; one primary action, not competing duplicates | Insensitive globally; repeated activation cannot queue work | Retry replaces Assess for a retryable latest terminal attempt; invalid/disappeared identity requires Refresh library first |
| Refresh library | Enabled | Insensitive; no implicit queued refresh | Never retries assessment; reconciles discovery only |
| Select installation / Library / Back | Enabled | Enabled for the last available list and session reports | Changes viewed workspace only, never job owner or collection state |
| Findings / disclosures / safe text selection | Enabled when data exists | Enabled on retained reports | No collection or evaluation side effects |
| Appearance | Enabled | Enabled | Does not restart work, rebuild report state or change game settings |
| Quit / window close | Close normally when idle | Show quit confirmation | No fake Cancel that merely abandons a still-running collector |

When another installation owns the active operation, show the busy-owner copy beside the insensitive action. Keep the active installation and **View attempt** reachable from Library. Revalidate availability at explicit submission. No batch selection, background queue or automatic retry is implied.

## Copywriting Contract

All substitutions come from the allowlisted display projection. Use sentence case and the same action names throughout. **Assess** and **Retry** deliberately retain the exact user-selected visible labels rather than expanding the primary button into a new verb/noun phrase. Their accessible descriptions name the target installation.

| ID / element | Exact copy and action |
|---|---|
| C01 — Primary CTA | **Assess**. Accessible description: Assess {game title}, {launcher}, installation {public key} |
| C02 — Retry CTA | **Retry**. Accessible description: Retry assessment for {game title}, installation {public key} |
| C03 — Prepared workspace | **Ready to assess** / Read the available setup evidence without changing game, launcher or system settings. Choose Assess to begin. |
| C04 — Library loading | **Discovering games…** / Looking for installations through supported launchers. |
| C05 — Empty heading/body | **No games discovered** / No selectable installations were found through the supported discovery methods. Open your launcher and check that the game is installed, then choose Refresh library. |
| C06 — Discovery error | **Could not load the game library** / Choose Refresh library to try again. If this continues, restart the application. |
| C07 — Refresh failed with prior list | **Library refresh failed** / Showing the previous discovery results. An installation may no longer be available. Choose Refresh library to try again. |
| C08 — Library action/count | **Refresh library**; **1 installation** / **{N} installations**. Count installations, not unique game titles |
| C09 — Partial result | **Partial result** / Some evidence or assessment coverage is unavailable. Review the gaps in each setup area. |
| C10 — Completed envelope | **Assessment finished** / This result contains the assessment returned for this installation. Review its evidence and limits. |
| C11 — Scope disclosure | This view shows existing assessment data only. Whole-setup assessment is not yet available. |
| C12 — Guard completion | **Guard: Monitoring completed**. Supporting detail: Monitoring completion does not establish complete assessment coverage. |
| C13 — Empty group | **No assessment findings returned** / Available evidence and recorded gaps are shown below. No findings does not mean no issues. |
| C14 — No group evidence | **No evidence collected for this area** / This result cannot establish the area's setup state. |
| C15 — No recorded gaps | **No recorded collection gaps** / The gap list is not a complete inventory of supported or unsupported checks. |
| C16 — Unselected detail | **Select a finding or gap** / Open an item from the overview to read its explanation and available evidence. |
| C17 — Explanation absent | **No further explanation recorded** / Review the available facts and collection limits below. |
| C18 — Empty disclosures | Sources: **No source citation recorded for this item.** Version checks: **No version check recorded for this item.** Collection diagnostics: **No collection diagnostic recorded for this item.** |
| C19 — Generic failed attempt | **Assessment failed** / The assessment could not finish. Choose Retry. If it fails again, restart the application. |
| C20 — Generic aborted attempt | **Assessment aborted** / Collection stopped before it could finish safely. Advice from this attempt is withheld. Review the available evidence, then choose Retry. |
| C21 — Previous result | **Previous result — Attempt {N}** / This result is from an earlier attempt in this session; it is not the result of the latest attempt. |
| C22 — Retained interrupted evidence | **Evidence from interrupted attempt — Attempt {N}** / Only safely retained evidence from this attempt is shown. Advice from this attempt is withheld. |
| C23 — No new report | **No report available for this attempt**. Add **Your previous result is still available.** only when a previous report for the same installation actually exists |
| C24 — Busy owner | **Assessment in progress for {game title} · {public key}** / Wait for this attempt to finish before starting another. Action: **View attempt** |
| C25 — Discovery busy restriction | **Library discovery is in progress. Wait for it to finish before starting an assessment.** |
| C26 — Identity unavailable | **Installation unavailable** / Choose Refresh library and select the installation again. Your earlier result, if shown, is unchanged. |
| C27 — Report navigation | **Library**, **Back to overview**, **View new result**, **View previous result**, **View attempt evidence** |
| C28 — Appearance | **Appearance**; **System**, **Light**, **Dark**. Help: Appearance changes apply to this session only. |
| C29 — System unavailable | **System preference unavailable** / System is using the light fallback. Choose Light or Dark to override it. |
| C30 — Quit active attempt | **Quit during assessment?** / Quitting discards the active attempt and clears results kept only in this session. Game and launcher settings are not changed. Buttons: **Keep assessing** (default and Escape response), **Quit application** (destructive) |
| C31 — Quit during discovery | **Quit during discovery?** / Quitting stops this session and clears its in-memory results. Buttons: **Keep discovering** (default and Escape response), **Quit application** |
| C32 — Session notice | **This session only** / Results are not saved automatically and will be cleared when the application closes. |

### Typed guard recovery copy

Show the actual report status as the heading; choose the explanation from the actual `GuardReason`. These explanations must not all collapse into “close the game.” A reasonless/unclassified failure uses the appropriate generic copy above, never an arbitrary error string.

| Typed reason / context | Explanation and recovery |
|---|---|
| `TargetRunning`, preflight block | The selected game is running. Close the game, then choose Retry. |
| `TargetRunning`, interrupted collection | A game process was detected during collection. Close the game, then choose Retry. Advice from this attempt is withheld. |
| `MissingInsight` | Process visibility is incomplete, so collection cannot safely continue. Check that the application can inspect processes for your user, then choose Retry. |
| `HostVisibility` | Collection is unavailable in this launch environment. Open the installed application directly as your normal user, outside a container, then choose Retry. |
| `MonitorStale` | Game monitoring stopped updating, so collection stopped. Choose Retry to start a new guarded attempt. Advice from this attempt is withheld. |
| `InvalidTarget` | The selected installation could not be validated. Choose Refresh library and select it again. |

Do not recommend sudo, guard bypass, killing processes, opening private paths or weakening process permissions. Service spawn/disconnection/panic failures use C19. The known installation-unavailable error maps to C26. Other current static error outcomes require a fixed allowlisted presentation mapping or the generic failure text; raw OS messages and panic payloads never reach widgets.

### Collection-gap labels

These are display labels for existing issues, not new coverage states. Preserve each typed issue in diagnostics, including the distinction between the two collection limits.

| Existing issue | Display wording |
|---|---|
| Missing | Source not present |
| Unreadable | Source could not be read |
| UnsafePath | Source did not meet read-only boundary requirements |
| Changed | Source changed during collection |
| TooLarge | Source exceeds the size limit |
| Limit | Collection limit reached |
| SelectionLimit | File-selection limit reached |
| UnsupportedFormat | Format is outside the supported parser subset |
| Cancelled | Collection stopped by the process guard |
| Ambiguous | Sources are conflicting or ambiguous |
| UnknownVersion | Version could not be established |
| UnsupportedChain | Launch chain could not be fully interpreted |
| NotCollected | Not collected in the current scope |
| RuntimeUnknown | Actual runtime use is unknown |
| ComponentIdentityUnknown | Exact component family or revision is unknown |
| LauncherChainsUnverified | Real launcher startup detection still needs validation |

## Keyboard, Accessibility and Overflow

- Use native widget roles, selected/expanded/insensitive/busy states, labeled relationships and meaningful `AdwNavigationPage` titles. Navigation titles are also tooltip/accessibility data: redact them like visible labels. Do not simulate controls using painted text or a WebView.
- Tab/Shift+Tab follows visible reading order: navigation and primary actions → active-attempt navigation → current list/group content → selected detail/disclosures. Composite lists are traversed by arrows, not hundreds of forced Tab stops. Header actions remain available without pointer-only hover affordances.
- Up/Down and Home/End move in lists; Enter/Space activates the focused row or control. Merely moving library focus never starts assessment. Within finding lists, selection may update wide-pane detail, but focus remains on the row until explicit activation or pane navigation. Narrow detail opens on activation, not on every arrow press.
- **Alt+Left** goes back one visible navigation level. **Alt+L** opens Library. **F6 / Shift+F6** cycles visible navigation/content panes; skip collapsed panes. **Alt+A** activates Assess only when the prepared workspace action is sensitive; **Alt+R** activates visible Retry under the same guard. **Ctrl+R** invokes Refresh library only when idle; it never queues work. **Ctrl+Q** follows the normal quit/confirmation path.
- Escape closes a popover or dismisses confirmation to its safe response. It does not cancel collection, quit the app or discard a result. Ctrl+C copies only selected, already-redacted text. Avoid overriding standard text-selection shortcuts.
- Initial library focus lands on the list after discovery without auto-activating its first row. Empty/error states focus their status heading or recovery action. Opening a workspace focuses its heading; Assess remains the next clear action, not a globally triggered default when Enter is pressed in a list.
- After explicit narrow detail activation, focus the detail heading; Back restores the originating row and scroll anchor. In wide view, clicking/selecting a row does not steal keyboard focus into details. Returning from Appearance restores its trigger. Returning from quit confirmation restores the initiating control.
- On terminal delivery, focus the outcome heading only if the user is still following that attempt and focus would otherwise remain on the newly insensitive submit control. Do not move focus away from another installation, a disclosure, selected text or a previous report. Expose outcome and stage changes through accessible status/state updates supported at the chosen API floor; do not require a newer announcement API. Speak stage changes, not elapsed-time ticks.
- A 2px visible focus outline is separate from the selected-row tint. Focus is not hidden by scrolling or banners. Essential status, origin and recovery text remains readable when icons are missing or colors are overridden.
- All report text, keys, source references, error explanations and group names wrap. Only redundant window-title chrome may ellipsize, with the complete sanitized identity in content. Button labels do not truncate to indistinguishable verbs; controls move/stack before that happens. Use vertical scrolling, not horizontal page overflow.
- Honor GTK animation preferences. Use native navigation transitions only; no custom reveal sequence, flashing warnings or animated charts. With animations disabled, a static busy symbol plus stage/elapsed text is sufficient. Theme changes and resizing preserve all interaction state.
- Verify keyboard and AT-SPI/Orca behavior on the actual native application. Accessible-widget properties and screenshots alone do not establish screen-reader usability.

## Appearance and Installed Entry

- D-10 locks an initial **System** preference with System/Light/Dark overrides. Starting each launch with System and keeping the override session-only are Phase 1 design choices adopted from the research recommendation, not separately stated user decisions; no report storage is reused for UI preferences.
- Use the default `StyleManager` with `ColorScheme::Default` for System, `ForceLight` for Light and `ForceDark` for Dark. System follows supported live preference changes. If `system-supports-color-schemes` is false, retain the selected System radio and show C29; do not claim detection succeeded.
- Present Appearance as a native popover with labeled, mutually exclusive choices, keyboard radio navigation and a visible selected state. Selecting one updates immediately without closing the report or starting work. Preserve high-contrast treatment independently of the color-scheme choice.
- The installed menu entry is named **GameSetupAdvisor**, launches the desktop directly without a terminal, and works outside the checkout. Follow the host-native user-local installation recommendation in research; no container/Flatpak delivery of the advisor. Both CLI names stay independently usable. Do not inspect/install packages, implement the icon or alter launchers as part of writing this artifact.

## Privacy and Safety Presentation

### Operational backend/testing amendment — 2026-11-03

This narrow amendment implements D-17; the original appearance approval remains intact. The dated RESEARCH addendum B1–B6 and synchronized VALIDATION supersede earlier X11-only operational commands. The completed dependency approval in `docs/desktop-dependencies.md` remains a separate historical authorization, not native acceptance.

- Normal launch uses safe pre-display `gtk::gdk::set_allowed_backends("wayland,x11")`, only **after** early inspection-worker dispatch. Respect supported explicit `GDK_BACKEND` ordering; strict Wayland failure must not silently fall back. No unsafe/environment mutation or forced X11 launcher. A genuinely unavailable Wayland connection may default to X11 with a truthful diagnostic. Xvfb/xauth are never product install/startup requirements.
- Show a noninteractive safe `Display backend: Wayland` / `Display backend: X11` diagnostic, retained in Appearance without adding a fourth appearance choice. It comes from the actual opened GDK display type, also emitted as a bounded fixed-vocabulary startup diagnostic. Do not infer it from session variables, expose socket/bus/private paths, or treat it as game display/GPU evidence. Xwayland counts as X11.
- The first production tracer and primary widgets/lifecycle/exposed-accessibility/installed-worker checks must run on actual host Wayland, with distinct X11 runs. Test scripts default to `--backend wayland --wayland-display host`; explicit X11 uses Xvfb. Headless CI explicitly selects provisioned headless Wayland as well as X11. Wrong/missing backend evidence, zero cases or missing required positives fail; headless Wayland never replaces installed host-Wayland menu/keyboard/appearance acceptance.
- **CI fixture correction, 2026-11-03:** Corrected RESEARCH B5 replaces plain no-input Weston-headless with official Noble Sway/wlroots headless/Pixman, a retained wtype virtual keyboard and independent wl-clipboard peers. Each owned private config/runtime/socket/IPC/bus session must pass real seat/input/focus, normal autohiding Appearance open/choice/dismissal and external clipboard transfer checks before its native suites. Preserve floating-window resize and 200% text coverage. Do not alter autohide, remove Appearance observations, use GTK_A11Y=test to satisfy external observations, substitute X11 or put Xvfb below Wayland. This CI fixture changes no product framework or local prerequisites; the host tracer remains independent.
- Synthetic host-Wayland tests may explicitly connect to the existing compositor's absolute socket while using private HOME/XDG/runtime and a fresh private D-Bus/AT-SPI session. Changing XDG_RUNTIME_DIR alone does not require a new local compositor. Clear inherited bus addresses/socket FDs; observe only the launched fixture PID with finite traversal/timeouts, actual nonempty name/description expectations and both deliberate leak controls. Never inspect real user apps or use the user's accessibility bus. GTK_A11Y=test role/presence checks remain insufficient for exposed values.
- Clipboard round-trips need a genuinely isolated display: keep host-connected widgets/accessibility suites free of clipboard read/write and external URL activation. The separate mandatory clipboard-privacy profile runs on Xvfb locally and on both private headless Wayland and Xvfb in CI. Retain actual copied-text assertions, positive values and sentinel checks, with separate scope/counts; no missing case is silently counted as passed. Human screen-reader/menu and all four held-out backstops still require witnessed evidence.
- Wayland copy proof requires independent `wl-paste` reads of actual native Ctrl+C selections and GTK async reads from a foreground `wl-copy` owner, with fresh nonempty Unicode values, exact byte equality, nonlocal ownership and data-control transfer evidence per B5. A same-process clipboard cache cannot pass. The owned-display-only capability sample in 01-09-01 does not replace 01-09-02's complete sentinel/selected-text matrix; neither profile may access the host clipboard. Setup is source-verified; integration remains unrun until the actual CI gate executes and passes.

The unprivileged read-only collector, private fixtures, unchanged files, worker env_clear/limits and lifecycle cleanup remain binding on every backend. No new local package installation or desktop-session change is authorized by this amendment. No implementation or native acceptance test has passed by writing it.

### Unchanged presentation boundaries

- Build widgets from a typed, allowlisted display projection; keep raw `Game` handles and private paths outside the widget tree. Redaction applies to text, tooltips, accessible names/descriptions, navigation titles, errors and diagnostic logs, not just visible report labels.
- Use sanitized game titles, existing public installation keys, known launcher/type names and public version labels. Unknown raw labels/values remain unknown. Do not expose account identifiers, raw launch commands, private paths or raw file contents through copy operations or detail expanders.
- Guard reasons and collection diagnostics explain a boundary; they never expose a button to bypass it. A progress spinner does not authorize parallel collection. Exactly one application collection/discovery operation may be active.
- The safe quit choice continues work. Confirmed **Quit application** must follow the research's process/worker cleanup boundary, not merely detach a receiver and leave collection running. No Cancel control is present unless a future cancellation contract actually stops guarded work safely.
- No sources/reviews are approved here. Current draft-only data is valid for Phase 1 display, not acceptance of useful multi-category advice. Keep historical/configured/included/manual evidence separate from runtime claims, including when GTK itself uses a GPU.

## UI Considerations

Probe completed 2026-11-02T15:22:15.454Z using the installed compiled UI-consideration engine and 12 authored surfaces. Under auto mode, detected kinds were reviewed against the contract and supplemented with explicit kind unions. Four initially unclassified surfaces were classified; no detected kind was dropped.

Coverage: **76 applicable, 76 resolved (72 explicit, 4 backstop), 0 unresolved, 0 unclassified, 0 dismissed**. This is specification coverage, not evidence that implementation tests have passed.

### Confirmed surface kinds

| Surface | Kinds |
|---|---|
| `library` | list-collection, interactive-control, static-content, nav |
| `library-coverage` | list-collection, static-content |
| `workspace-header` | nav, static-content, interactive-control |
| `attempt-status` | static-content, interactive-control, nav |
| `report-summary` | list-collection, static-content |
| `setup-groups` | list-collection, static-content, nav |
| `finding-detail` | list-collection, static-content, interactive-control, nav |
| `attempt-evidence` | list-collection, static-content, nav |
| `appearance` | form, interactive-control, nav, static-content |
| `quit-confirmation` | interactive-control, nav, static-content |
| `installed-entry` | nav, interactive-control, static-content |
| `symbolic-icons` | media, static-content |

### Explicit acceptance truths

Each bullet below is resolved with `verification: explicit` and must be lifted as a truth string into the implementing plan. Copy references point to the Copywriting Contract above rather than duplicating its text.

- **UI-library-empty:** Zero discovered installations renders C05 and Refresh library, with discovery coverage still reachable; no assessment starts automatically.
- **UI-library-loading:** Initial discovery renders C04 until terminal delivery; refresh retains the prior list with a refreshing state instead of claiming zero games.
- **UI-library-error:** Initial discovery failure uses C06; refresh failure uses C07 and retains the prior list. Failure is not rendered as an empty successful library.
- **UI-library-populated:** Render a unified list sorted by safe title, launcher/type and full public key, with separate independently selectable installation entries.
- **UI-library-partial:** Retain discovered rows and all discovery gaps, disabled-integration information and support-tool exclusions; partial discovery does not imply complete library coverage.
- **UI-library-overflow:** The list scrolls vertically at the supported minimum window and enlarged text settings; rows grow rather than clip essential identity or controls.
- **UI-library-zero-one-many:** Count installations using C08 singular/plural forms; begin with no activated selection even for one row, and retain every independent row for many installations.
- **UI-library-long-text:** Long sanitized titles and public keys wrap, including distinguishing key suffixes; tooltips and accessible labels use the same safe identity.
- **UI-library-coverage-empty:** Coverage remains reachable with zero games or zero recorded gaps; an empty gap collection never claims complete discovery or supported-check coverage.
- **UI-library-coverage-loading:** Before discovery completes, coverage reflects a pending discovery state; during refresh it remains attributable to the prior discovery result.
- **UI-library-coverage-error:** Discovery failure remains visible through C06/C07 and retains any prior coverage; unavailable coverage is not replaced with an all-clear indication.
- **UI-library-coverage-populated:** Expose original discovery issues, integration detection/policy labels and excluded-support-tool count without introducing a policy editor.
- **UI-library-coverage-partial:** Show successful discovery evidence and unresolved issues together, preserving their original issue/source distinctions.
- **UI-library-coverage-overflow:** Coverage content scrolls and wraps within the library at narrow widths and larger text settings without hiding access to installation rows.
- **UI-library-coverage-zero-one-many:** Zero, one and many discovery gaps use truthful counts and readable lists, without artificial filler or omitted records.
- **UI-library-coverage-long-text:** Long safe coverage explanations wrap; raw private paths, account identifiers and unfiltered errors are absent.
- **UI-workspace-header-loading:** During an active operation Assess/Retry is globally insensitive, while Library and Appearance remain usable and C24/C25 identifies the busy owner or discovery.
- **UI-workspace-header-error:** Recovery uses the actual outcome/reason and explicit Retry; a disappeared installation uses C26 and requires rediscovery rather than a title-matched substitute.
- **UI-workspace-header-overflow:** At 640sp and below, full installation identity moves beneath reachable header actions; narrow or short windows retain usable navigation and controls.
- **UI-workspace-header-long-text:** The complete safe installation identity remains available in content even if redundant titlebar chrome ellipsizes; action labels do not truncate into indistinguishable verbs.
- **UI-attempt-status-loading:** Only actual work events advance the named stage; monotonic elapsed time updates at most once per second, with no fabricated percentage, ETA or stage.
- **UI-attempt-status-error:** Blocked, Aborted and Failed remain distinct and use their typed reason/recovery mapping; completed monitoring never substitutes for completed assessment coverage.
- **UI-attempt-status-overflow:** Long outcome banners scroll with reading content at small window heights; the owner and reachable recovery/navigation controls are not obscured.
- **UI-attempt-status-long-text:** The full safe owner identity, outcome and recovery explanation wrap, and late results keep their original owner even after selection changes.
- **UI-report-summary-empty:** Without a finalized report, show the prepared state or C23 as appropriate rather than an empty successful-report shell.
- **UI-report-summary-loading:** A retained report is labeled Previous result during a new attempt; progress and terminal delivery belong to a separate immutable attempt identity.
- **UI-report-summary-error:** A failed, blocked or aborted attempt never replaces the prior finalized report; the new outcome is presented separately for the same installation key.
- **UI-report-summary-populated:** Display the selected report identity, returned assessment status and guard status separately, retaining the scope disclosure and actual review/evidence distinctions.
- **UI-report-summary-partial:** A usable Partial report opens directly with C09 and recorded gaps; no empty-gap inference, success score or coverage denominator is introduced.
- **UI-report-summary-overflow:** Summary identity, status and limits wrap and scroll at the supported minimum window and 200% text size, leaving actions reachable.
- **UI-report-summary-zero-one-many:** Render one selected report at a time; absent, previous and latest-attempt records remain distinct, without creating a persistent or browsable attempt archive.
- **UI-report-summary-long-text:** Long report identity and limits remain readable and untruncated in content; every rendered field passes through the safe display projection.
- **UI-setup-groups-empty:** All five setup headings remain visible when no findings exist, with C13/C14/C15 chosen from actual available evidence and recorded gaps.
- **UI-setup-groups-loading:** Retained groups remain readable during a new attempt and keep their report identity; no group is fabricated for unfinished collection.
- **UI-setup-groups-error:** An issue affecting one source or area remains visible with its typed wording while independently returned facts in other groups remain readable.
- **UI-setup-groups-populated:** Use the five locked groups in order and explicit typed mappings; assign each original gap to one owning group or Report-wide limits without double-counting.
- **UI-setup-groups-partial:** Every original coverage gap remains reachable alongside findings and evidence; findings, declarations and recommendation review states stay distinct.
- **UI-setup-groups-overflow:** Grouped findings scroll independently of detail at normal widths; adaptive navigation preserves focused item, selection and scroll anchors.
- **UI-setup-groups-zero-one-many:** Zero findings retains the headings, one finding creates one row, and many findings remain fully reachable through scrolling without pagination or silent summary limits.
- **UI-setup-groups-long-text:** Finding titles, coverage labels and uncertainty wrap at narrow widths and larger text sizes rather than being hidden behind ellipsis.
- **UI-finding-detail-empty:** An unselected item uses C16; absent explanation uses C17, and empty Sources/Version checks/Collection diagnostics disclosures use their C18 rows.
- **UI-finding-detail-loading:** Opening details or disclosures performs no new host collection or network fetch and preserves the captured report identity while another attempt runs.
- **UI-finding-detail-error:** Missing or unsupported evidence stays explicit; source-opening is limited to user-activated approved public citations, with all other text remaining safe plain text.
- **UI-finding-detail-populated:** Show the existing finding/review label, concise explanation, key facts and uncertainty before initially collapsed technical disclosures.
- **UI-finding-detail-partial:** Distinguish unspecified optional values, unsupported unknown values, evidence kind and origin; missing semantics are not inferred as defaults, false or no issue.
- **UI-finding-detail-overflow:** At narrow widths use Back to overview and restore the originating row/scroll position; wide mode retains side-by-side groups and details.
- **UI-finding-detail-zero-one-many:** Technical disclosures explicitly handle no entries, one entry and multiple entries while preserving each existing source or diagnostic identity.
- **UI-finding-detail-long-text:** Public identifiers, safe URLs, values and explanations wrap and remain selectable; private content and input-interpolated markup never enter the detail widgets.
- **UI-attempt-evidence-empty:** An attempt without returned evidence uses C23, mentioning an earlier result only when one exists for the same installation.
- **UI-attempt-evidence-loading:** Only safely returned attempt evidence is displayed; active work shows actual attempt progress and any separately labeled prior finalized report.
- **UI-attempt-evidence-error:** Retained evidence from an interrupted attempt remains labeled with that attempt's typed status and withholding notice, never as a new successful assessment.
- **UI-attempt-evidence-populated:** Every retained fact remains bound to its full installation key and immutable attempt token; View previous result returns to the independent earlier report.
- **UI-attempt-evidence-partial:** Preserve safely returned facts and their original limits; missing evidence and withheld advice are not filled from the prior report.
- **UI-attempt-evidence-overflow:** Retained-evidence views use the same scroll, adaptive navigation and focus-restoration rules as normal detail without hiding the interruption label.
- **UI-attempt-evidence-zero-one-many:** No payload uses C23; returned payloads with zero, one or many facts preserve attempt identity and explicitly retain their available diagnostics and gaps.
- **UI-attempt-evidence-long-text:** Long safe evidence and attempt labels wrap; raw paths, account identifiers, raw commands and error payloads remain absent from all widget properties.
- **UI-appearance-empty:** The popover always has exactly one selected choice from System, Light and Dark, with System selected on application launch.
- **UI-appearance-loading:** Appearance changes apply without restarting collection, replacing report state or losing focus/scroll; real work remains associated with its original attempt.
- **UI-appearance-error:** Unsupported System preference retains the System selection, uses the light fallback and C29, and permits explicit Light or Dark override.
- **UI-appearance-partial:** Unavailable system preference is not represented as successful detection; high-contrast treatment independently takes precedence over application palette overrides.
- **UI-appearance-overflow:** All three choices and their support explanation remain keyboard-reachable inside the supported minimum window and enlarged text setting.
- **UI-appearance-long-text:** Appearance help and fallback text wrap and remain readable; returning from the popover restores its trigger focus.
- **UI-quit-confirmation-loading:** Closing during active work opens the matching C30/C31 confirmation with its keep-working response as default and Escape response; dismissal does not abandon collection.
- **UI-quit-confirmation-overflow:** Confirmation copy and both actions remain reachable at the supported minimum size and enlarged text settings, with the safe response initially focused.
- **UI-quit-confirmation-long-text:** Confirmation text wraps without clipped consequences or indistinguishable actions; focus returns to the initiating control when confirmation is dismissed.
- **UI-installed-entry-loading:** The installed GameSetupAdvisor entry launches the desktop without a terminal or checkout dependency and enters the real library discovery state.
- **UI-symbolic-icons-empty:** Missing symbolic icons leave the same meaningful visible labels and accessible control names in place.
- **UI-symbolic-icons-loading:** Labels and actions remain understandable while native icon lookup/rendering occurs; no remote media fetch or icon-dependent assessment state is introduced.
- **UI-symbolic-icons-error:** Icon-theme lookup failure falls back to meaningful text rather than hiding the action or changing the outcome semantics.
- **UI-symbolic-icons-populated:** Use native symbolic icons at the declared geometry with accompanying text; icons and color never substitute for report-status or evidence labels.
- **UI-symbolic-icons-overflow:** Icons do not displace essential text or reduce the declared action hit area when the window narrows or text grows.
- **UI-symbolic-icons-long-text:** Long safe control/accessibility labels remain readable with icons present or absent; icon-only status meanings are not introduced.

### Resolved backstop truths

These remain held-out native/lifecycle acceptance checks. Lift each object with its flat scalar `verification: backstop` field; missing explicit evidence at verification means `human_needed`, not a pass.

```yaml
- statement: "UI-quit-confirmation-error: Exercise confirmed close while the active operation or worker fails; verify the application follows the cleanup boundary, leaves no unowned worker or later guarded reads, and never treats receiver detachment as cancellation."
  verification: backstop
- statement: "UI-installed-entry-error: Check the actual target desktop's menu-launch failure path for an unavailable executable or native dependency; record whether failure is visible and preserves the normal unprivileged launch boundary."
  verification: backstop
- statement: "UI-installed-entry-overflow: Inspect the installed application-menu entry at the target desktop's enlarged text/layout settings; verify its name/icon remain recognizable and activation reaches the intended desktop executable."
  verification: backstop
- statement: "UI-installed-entry-long-text: Check the GameSetupAdvisor menu entry's visible and accessible name in the actual desktop menu, including constrained layout; record any host-controlled truncation that prevents identification."
  verification: backstop
```

## Registry Safety

| Registry / source | Blocks used | Safety gate |
|---|---|---|
| shadcn official | None | Not applicable — native Rust/GTK, no shadcn initialization |
| Third-party web registries | None | Not applicable — none declared or fetched |
| Cached crates.io toolkit packages | Native GTK/libadwaita wrappers listed above; not adopted | Export/file/version inspection performed 2026-11-02; this is inventory evidence, not dependency approval. Target-lexicon license/native-library checkpoint remains required before adoption |
| Fonts, media and icon assets | Desktop fonts/symbolic icon lookup; future original app icon | No remote font/media downloads or third-party UI blocks introduced by this contract |

## Verification Handoff

These are requirements for the executor/auditor, **not checks completed during UI research**. Use synthetic typed fixtures and the proposed native harness in `01-RESEARCH.md`; do not replace native tests with browser tooling.

1. Exercise startup, refreshing, empty, failed and partial discovery; 0/1/many rows; equal titles with distinct keys; removed installations; support-tool exclusion and disabled-integration coverage. Selection alone must not invoke analysis.
2. Exercise every report status and every guard reason; Partial with completed guard must stay Partial. Compare projected setting/advice/review/source meanings against the same structured report used by CLI, not independently collected live runs.
3. Drive real progress events, no-event startup, long-running stages and fast completion. Blocked preflight must never display a collection stage. Repeated activation, shortcut use and selection changes cannot create concurrent or relabeled jobs.
4. Verify previous Partial result → failed/aborted/blocked retry; retained attempt evidence; absent previous result; result arrival after changing installation or while reading old detail. Assert original report identity/content is unchanged and no snapshot persistence occurs.
5. Validate at 1200×800, 960×720 and 480×480, plus larger text at 200%, long safe titles/keys/citations, all groups empty and many findings. Test breakpoint changes with focus in each pane; no inaccessible controls, lost scroll, clipped uncertainty or horizontal window overflow.
6. Test System/Light/Dark, unsupported System fallback, high contrast, disabled animations, keyboard-only drill-down/Back, theme changes during collection, and focused/insensitive/selected control contrast. Record actual Wayland/X11 and AT-SPI/Orca environments; unavailable is not passed.
7. Inject synthetic private sentinels into path/account/raw-command/unknown-value fields; inspect display projection, widget tree, tooltips, accessible properties, clipboard-selected text and safe errors. No private sentinel or inferred GUI-GPU game fact may appear.
8. Verify installed menu launch, close-confirmation behavior and real worker cleanup through the research's native/installed tests. Keep source approval, native usability, worker containment and real launcher verification as separate claims.

## Sources and Decision Provenance

| Source | Applied decisions / evidence |
|---|---|
| `01-CONTEXT.md`, decisions D-01–D-16 | All 16 locked workflow, layout, appearance, continuity and installation choices |
| `01-CONTEXT.md`, D-17 (2026-11-03); RESEARCH backend addendum B1–B6 | Wayland-preferred runtime and backend-proven testing; Xvfb is X11-test-only; operational amendment, not a new appearance questionnaire |
| `01-RESEARCH.md`, Standard Stack and Architecture Patterns | Conditional GTK/libadwaita stack; direct library/worker integration; actual progress; session-only continuity/theme override; native installation and API floor |
| `.planning/REQUIREMENTS.md`, UI-01–03, CORE-01, SAFE-01–02; `.planning/ROADMAP.md` Phase 1 | Required states/navigation, shared semantics, privacy, read-only boundaries and later-phase exclusions |
| `Cargo.toml`, `Cargo.lock`; cached package manifests/exports | No in-project UI system; candidate version/inventory facts recorded above |
| `src/collection/model.rs`, `src/collection/presentation.rs`, `src/model.rs`, `src/guard/mod.rs` | Installation identity fields, exact typed status/reason/issue/evidence vocabularies; missing versus unknown semantics |
| Auto-mode delegated discretion | Palette, four-size/two-weight typography, spacing, named surfaces, desktop breakpoints, focus/keyboard behavior and exact recovery copy |

Current library documentation was checked through Context7 and official references on 2026-11-02. Documentation examples using APIs newer than the declared floor are not authorization to adopt them:

- GTK Rust accessibility: https://gtk-rs.org/gtk4-rs/stable/latest/book/accessibility.html
- GTK CSS properties and version limits: https://docs.gtk.org/gtk4/css-properties.html
- Libadwaita split navigation: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/class.NavigationSplitView.html
- Font-scaled breakpoint/navigation guidance: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/migrating-to-breakpoints.html
- Appearance handling: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/method.StyleManager.set_color_scheme.html
- Quit confirmation API and since-1.5 boundary: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/class.AlertDialog.html

Documentation was treated as reference data. Generated `javascript:void(0)` documentation navigation links were not followed or imported into the application contract.

## Checker Sign-Off

- [x] Dimension 1 Copywriting: PASS — Quit application refinement confirmed
- [x] Dimension 2 Visuals: PASS
- [x] Dimension 3 Color: PASS
- [x] Dimension 4 Typography: PASS
- [x] Dimension 5 Spacing: PASS
- [x] Dimension 6 Registry Safety: PASS
- [x] Dimension 7 Inventory Provenance: PASS

**Approval:** approved by independent review and targeted confirmation on 2026-11-02: 7 PASS, 0 FLAG, 0 BLOCK. The orchestrator-owned UI-consideration probe is complete. Dependency-adoption approval and implementation verification remain separate.
