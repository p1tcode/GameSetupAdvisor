# Product scope and next work

Updated 2026-12-09. This is the single current plan. Historical planning is
recoverable through [Git history](docs/archive.md).

## Product goal

Help people understand and improve a Linux game's setup through automatic,
read-only collection and researched guidance in a modern visual desktop app.
Cover game, launcher/wrapper, runner, graphics, system and display configuration.
Prioritize rules shared across games by launcher, runner, renderer and saved settings.
Reserve title-specific rules for documented exceptions. Keep the desktop and CLI on the same evidence.

Evidence means collected settings, configuration precedence, installed components,
hardware/system facts, documented prerequisites and known conflicts. Match these
clues with technical sources. Do not use personal impressions, outcome ratings,
diagnostic sessions, benchmarks or measured gains to calculate advice or priority.
The deterministic core needs no LLM. FPS monitoring belongs in tools such as
MangoHud; the desktop FPS goal and frame-limit overview remain hidden. Retain cap
configuration for supported misconfiguration checks, not default cap recommendations.

## Visual contract

- Lead with the exact setting or `VARIABLE=value`, a labeled verdict, proposed
  value/removal when supported, and one short explanation. A text report split
  across cards does not satisfy this requirement.
- Make established interactions visible. Use red for established problems,
  yellow for changes to consider and green for reviewed keep/cleanup states.
  Missing evidence, unresolved syntax and unreviewed advice stay neutral.
- Search and filter by category, status and priority. Keep technical evidence,
  source revisions, applicability, manual steps and undo in copyable detail dialogs.
- Label library cards by launcher and show each launcher's matching count as the
  user searches. Combine launcher, search and suggested-change filters. Identify
  session results and dated saved captures on the cards.
- Open the newest attempt by default. Preserve per-installation identity, explicit
  result selections and saved filters when navigating. Support keyboard use, smaller
  windows and System/Light/Dark appearance; color never carries status alone.
- Assessment and collection remain read-only. Explicit opt-in `gsa-run` launch
  profiles (`launch_profile.rs`, `gamescope_profile.rs`, `tweak_catalog.rs`) and
  reversible Lutris/Heroic/Faugus launcher setup (`launcher_setup.rs`) write only
  when requested by the user, using `O_NOFOLLOW`, `flock`, atomic writes, and `.bak`
  backups. Explicitly saved history is historical, keeps capture times and never
  masquerades as a new assessment. Comparison shows differences, not performance
  scores or proof that missing evidence means a setting was removed.

## Delivery phases

| Phase | State | Delivered behavior / remaining work |
| --- | --- | --- |
| Project cleanup | Implemented | Generated planning and project-agent configuration removed; concise current docs replace parallel ledgers. |
| Visual assessment | Implemented | Recommendations-first results, searchable settings and evidence views, categorized **Tweaks** and **Gamescope** tabs (`tweaks_view.rs`, `gamescope_section.rs`), **Global Profile** (`global_profile_view.rs`), **Review & Apply…** / **Manage…** dialogs (`apply_profile_dialog.rs`), opt-in launch summary splash (`launch_splash.rs`), themes, and responsive layouts. |
| Collection and recovery | Implemented | Guarded read-only assessment, preserved interrupted evidence, retry context, bounded large-log import and honest coverage gaps. |
| Reviewed guidance | Implemented | Nineteen published checks cover Steam wrapper placement and Gamescope overlays, Proton defaults and debug logging, CPU and power policies, GPU selectors, renderer and cache settings, Vulkan driver filters, and frame generation in Space Marine 2 and Cyberpunk 2077. A change can be rechecked against a fresh assessment. |
| Desktop history | Implemented | Explicit save, reopen after restart, visual comparison and confirmed removal of local captures, including interrupted attempts. |
| Launch configuration coverage | Implemented | Exact Proton switches and aliases; misplaced assignment help; Faugus/Lutris/Heroic saved-source precedence and tool checkboxes; Heroic multi-store discovery (Epic/Legendary, GOG, Amazon/Nile, Sideload); native route boundaries; portable host-tool and wrapper checks. |
| Cascading `gsa-run` profiles & CLI | Implemented | `launch_profile.rs` (76 allowlisted env keys + 2 wrappers), `gamescope_profile.rs`, `tweak_catalog.rs`, `launcher_setup.rs` (`enable_gsa_run` / `disable_gsa_run` / `restore_launcher_backup` with `.bak` rollback), `bin/gsa_run.rs` (auto-matching via `index.json`, `--dry-run`, `--game`, `--global-only`), and `cli/profile.rs` (`gsadvisor profile {path, show, set, clear, enable-launcher, disable-launcher, restore-launcher}`). |
| Distribution packaging | Implemented and validated | Local release bundle (`gsadvisor`, `gsadvisor-desktop`, `gsa-run`) with checksums/notices, app icon and metadata, About dialog and installer ownership/rollback checks. |
| Native acceptance | Automated checks passed; owner testing pending | Seven private Wayland recovery, five lifecycle and three X11 keyboard/history cases passed on the installed build. Real-desktop and screen-reader acceptance remains open. |

All independent implementation and automated verification for this milestone is
complete. The combined testing handoff covers the installed build; actual desktop
acceptance remains with the owner. Research follow-ups below are outside the
completed implementation batch and do not represent approved tuning actions.

The coding agent reviews and approves advice under the owner's delegated authority.
Record exact sources, applicability, exclusions, action and undo in
[advice review](docs/advice-review.md) before publishing. Tests validate the
implementation; they do not approve the recommendation. Ask for missing user intent
or setup facts, not technical sign-off.

## Current coverage and limits

- Steam/GOverlay assignments retain order, selected profile and Tweaks state.
  Supported overlaps show each value and established precedence. An unselected
  global profile is comparison-only. Missing overrides, failed reads and unresolved
  syntax have distinct states. Steam assignments do not require `env`.
- Configured Proton switches preserve literal spelling. Exact reviewed runner
  identity can explain nonempty text switches and fixed Wayland/SDL alias order;
  unsupported/custom runners remain neutral. No generic switch values are recommended.
- Faugus global environment overrides game launch assignments; Lutris merges by
  key and Heroic replaces its environment list. Cards show saved tool checkboxes
  and their sources. These saved-layer checks do not verify generated runtime
  environment or enable new tuning advice. Native Faugus/Lutris routes skip PE
  inspection. Lutris matches named Wine and Proton installations, reports the
  source of each graphics checkbox and checks for a conflicting game-only WineD3D
  override when the Proton and umu evidence supports it.
- Low-latency setup verification identifies the exact runner entry script and four
  alternate DLLs. It can recognize a saved request and explain the verified
  WineD3D interaction. Game/API/Reflex/waitable integration, frame-generation
  compatibility and actual pacing remain separate; no blanket enable/disable advice.
- Wrapper file cards distinguish explicit launch paths from host/working-directory
  candidates. Read-only metadata can identify a missing explicit host file or no
  execute mode bits, without running it or claiming PATH/container availability.
- Standard DXVK, VKD3D-Proton and NVAPI references come from a reviewed official
  CachyOS archive. Tiles distinguish partial/full installed-file matches from runner
  metadata. Custom/uninspected files stay unverified. Matching installed files
  does not establish loaded versions or authenticate the whole runner.
- Reviewed cache guidance handles unintended Mesa/VKD3D disable overrides and
  OpenGL software rendering only within stated scope. Vulkan driver filters retain
  select exceptions and list precedence; custom paths stay private.
- CPU policy collection distinguishes launch requests, daemon-name observations,
  saved GameMode/ananicy/falcond policies and CPU governors. Conditional overlap
  advice needs shared controls and applicable rules, not merely two installed tools.
  GOverlay's GameMode checkbox and Steam command are checked separately.
- GPU inventory includes safe PCI model labels and kernel-driver context. PCI order
  is never a Vulkan index, and a kernel driver does not identify the active
  user-space renderer. Complete inventory can support scoped stale-selector cleanup.
- Existing Proton logs are optional historical context. The supplied 78.8 MB log
  imports through bounded streaming. Missing log messages do not prove failure or
  create a task to capture gameplay. Ordinary Assess/Retry does not reopen logs.
- History uses immutable redacted captures. Visual comparisons separate saved
  settings, inspected files, system context, collection coverage and recorded advice.
  Individual saved copies can be removed with confirmation; current results remain.
  No automatic save, automatic reassessment, telemetry or private uploads.

## Verification and remaining acceptance

The installed desktop build is `62e43521f7f2` (2026-11-22). Its SHA-256 matches the
tested release binary. The installer updated the application menu without launching
a window. Routine UI tests use private Xvfb or headless KWin, never the user's
desktop or clipboard.

The local x86_64 archive is in `target/dist/`, with a SHA-256 sidecar, payload
manifest and dependency notices. Unpack/checksum, CLI startup and temporary
install/update/removal checks passed, preserving saved app data. It requires
compatible system libraries (this build needs GLIBC 2.39, GTK 4.14+ and
libadwaita 1.5+); it is a development archive, not a published release.

The shared code gate passes: formatting, all-feature compilation, strict Clippy,
Rust LSP, Rust/Python tests, schema/old-capture compatibility, privacy/guard contracts,
CLI/inspection smoke tests and large-log streaming. Private GTK tests cover
narrow/light/dark layouts, exact values, copyable evidence, conditional guidance,
history save/restart/compare/removal, Proton literals/aliases, launcher sources,
wrapper checks, About and interrupted-result withholding. Dependency checks last
passed 2026-11-22. The LSP client now handles bounded server-requested diagnostic
retries; repeated cancellations or errors still fail the gate.

The 2026-11-18 build passed all seven private Wayland recovery cases, five Wayland lifecycle
cases and three X11 keyboard cases. History includes real-key save/restart/compare,
safe removal cancellation, confirmed removal and saving the retained result again.
Run these suites serially: an earlier concurrent quit-dialog check failed, then
passed unchanged in isolation. Guard helpers affect shared process visibility.
Actual host-Wayland recovery/keyboard and screen-reader acceptance remain open;
Orca is not installed here. The 2026-11-06 host run of `87a051a9dd06` passed
assessment/lifecycle, but hostile-desktop, hostile-worker and target-running failed;
visibility-incomplete was interrupted. Private passes do not explain or close those
host failures. The optional publication diagnostic has a protocol-parser failure
and supplies no acceptance evidence. Further host windows/input need an agreed
user testing window; see [native checks](docs/development.md#native-ui-checks).

The separate intermittent process-read stop was reproduced and fixed: terminal
leaders with remaining threads require bounded, complete task inventories and exit
proof. Unreadable/live/replaced tasks still stop collection. Ten consecutive
read-only Space Marine 2 assessments completed 39 file checks under owned process
exit activity on 2026-11-18. A later real capture matched the low-latency script/four
DLLs, standard VKD3D 4/4, NVAPI 2/2 and inspected DXVK 4/8 references. The final
release assessment again completed 39 file checks, retained the selected GOverlay
`VKD3D_CONFIG=descriptor_heap`, collected six literal Proton switches and found the
explicit GOverlay wrapper with executable mode bits. With advice catalog 0.3.10, that combination and the saved frame-generation flag produce one conditional change to use standard D3D12 pacing. Partial
coverage remains explicit. These are setup observations, not gameplay compatibility
or performance claims.

On 2026-11-22, all 16 Steam and two Lutris installations completed a guarded
assessment with catalog 0.3.14. Space Marine 2 and Counter-Strike 2 had suggested
edits. World of Warcraft
and Battle.net both matched the installed CachyOS Proton 11.0.20261015-slr build
and had no saved DXVK or VKD3D checkbox override. Seven temporary release-CLI
assessments verified the conditional WineD3D edit for two unrelated titles and its
exclusions. Private desktop checks covered dated library badges, combined filters
and history updates after save, restart and removal. The private X11 keyboard
checks cover focus restoration when a badge changes. Both installed headless
Wayland startup paths displayed the coverage summary in the header and details.

## Follow-up coverage

Use the [research queue](docs/advice-review.md#wiki-and-known-issue-research) to
prioritize verified wrapper availability, supported runner launch routes, scoped
runtime/resource issues and specific game fixes. Each needs an exact affected
scope; an open issue, distro name or newer version alone is insufficient.
Broaden cap/wrapper translation and launcher coverage where useful configuration
advice is supportable. Preserve deliberate workarounds and shared profiles.

Remote knowledge retrieval and advanced priority logic remain outside this
milestone. No automatic web ingestion or private uploads are introduced.
The milestone is accepted when the owner can select a real game, understand exact
settings and justified changes, inspect/undo manually, save/compare results and
recover from failures on the actual desktop. Measured gains are not required.
