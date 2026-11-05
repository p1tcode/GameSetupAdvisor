# Decision log

## 2026-10-31 — Phase 0 foundation

The product decisions in PLAN.md revision 2 remain authoritative. The entries
below record implementation choices made within that scope.

| ID | Decision | Rationale / status |
| --- | --- | --- |
| D001 | One Cargo package with a core library and two thin binaries | Both `gamesetupadvisor` and `gsadvisor` call the same CLI module. `cargo install --path . --locked` can install both without a packaging-specific symlink. |
| D002 | Rust 1.99.1, edition 2024, MIT | Toolchain verified locally. Preserve the remote's MIT license, copyright 2026 Per Ivar Thorrud. |
| D003 | Keep the existing upstream Git history | `main` tracks `origin/main`; `origin` uses the supplied SSH URL. Initial history was fetched over HTTPS because SSH host-key verification failed. |
| D004 | Pure Rust rule functions plus TOML metadata | Avoid a general-purpose rule language in the MVP. Typed predicates handle unknowns, component families and conflicts; data describes settings, sources and revision bounds. |
| D005 | Built-in knowledge for the first vertical slice | Compile the versioned catalog into the binary. No competing external-directory precedence and no network lookup. Record schema, knowledge version and content hash in later reports. |
| D006 | Small initial catalog | The selected Phase 1 scope and deliberately deferred entries are in `catalog.md`. Every real recommendation needs a source-verified rule; human review is not yet recorded. |
| D007 | Family-specific, conservative version comparison | Preserve raw labels. Compare only recognized versions within the same component family and channel; unknown, floating and cross-fork comparisons remain unknown. Details in `catalog.md`. |
| D008 | Prefer `object` for PE structure; probe `pelite` for version resources | Synthetic x86/x64 fixtures exposed an export-alignment limitation in `pelite` 0.10.0. `object` 0.40.0 read those imports/exports. No parser is added to the production dependencies before Phase 2 robustness work. |
| D009 | Unprivileged `/proc` polling is the guard baseline | Basic metadata remained readable for the synthetic non-dumpable child. No evidence justifies widening the allowlist to `environ`. Real launcher-chain and cancellation guarantees still need Phase 2 verification. |
| D010 | No runtime inspection capability in the scaffold | Current commands are help/version only. The core/CLI boundary is established before adding observations or reading host configuration. |
| D011 | Pin CI actions and developer-tool versions | CI uses the same toolchain and quality gate; cargo-deny 0.20.2 checks licenses, advisories, sources and dependency bans. |
| D012 | Declare coverage from evidence, not directory presence | A Flatpak Steam data directory is present, but the Flatpak executable is unavailable. Report data presence without claiming an installed/runnable Flatpak application. |

### Still to settle in the relevant phase

- Phase 1: typed observation/report schemas, redaction types, limited launch-option
  grammar and the proposed read-only I/O interface. Allowlisted external commands
  need a side-effect review; merely omitting a write method from a trait does not
  prove subprocesses cannot write.
- Before real recommendations: human review of the pinned source register and
  exact rule applicability. Source inspection by the coding agent is not that review.
- Phase 2: worker entry point, protocol, resource limits, parser integration,
  cancellation bounds, and process identity across the four launcher chains.
- Before adapter collection: bootstrap target identity without reading level-1
  configuration before the guard permits it. Explicit manual identity or an
  existing registration can supply it; the discovery contract needs to be written.
- Phase 3: verified Steam client/build coverage, Faugus non-empty game records,
  SQLite snapshot consistency, and system-profile collection methods.
- Before publication: repeat the name collision check and resolve SSH access.

The Phase 0 setup step did not push or publish the project.

## 2026-10-31 — Rust development tooling

- Include `rust-analyzer` and `rust-src` in the existing Rust 1.99.1 toolchain pin.
  The server is editor-independent. The chosen editor is Neovim; at the user's
  request Rust support is added to the existing personal native-LSP configuration,
  reusing its completion, keymaps and format-on-save. VS Code-specific files were
  removed. The portable setup is documented in `development.md`.
- Use `.cargo/config.toml` aliases for consistent target/feature coverage.
- Use `scripts/validate.py` as the shared local and CI entry point. Code checks
  include the server executable, formatting, compilation, Clippy, tests, strict
  documentation validation and the existing unprivileged smoke check. Dependency
  validation uses the pinned cargo-deny version and existing allowlist.
- Keep dependency installation explicit. Missing tools or failed checks produce
  nonzero exits; no check is silently skipped by the default validation command.
- Verified Neovim attachment, Cargo workspace discovery, completion capabilities,
  Clippy settings, semantic hover and rustfmt edits with the installed server.
  The headless probe waits for rust-analyzer to finish workspace loading before
  requesting formatting. See `development.md` for setup.
- Added `scripts/dev.sh` to run full validation and then launch the CLI, defaulting
  to help and forwarding supplied arguments. Invocation from outside the project
  passed all validation checks and displayed CLI help successfully.

## 2026-10-31 — Phase 1 manual-input core

- Phase 0 was committed as `c16498c`. At the user's request, Git commits use the
  chosen repository-local author identity, with a clear commit per engineering phase.
- Add `register`, `list`, `check` and `schema` to both command names. Named profiles
  are create-only records in the XDG configuration area. Runtime writes are limited
  to these explicit registrations; checks render to stdout.
- Keep assessment pure and restricted to supplied/stored facts (analysis level 0).
  No game path lookup or host collector is connected before the Phase 2 guard.
- Use serde and schemars for typed JSON/schema, TOML for compiled-in catalog
  metadata, and SHA-256 for its content identity. Schema validation is a development
  dependency with external HTTP/file resolution disabled. Rustix provides safe
  descriptor-relative storage operations while the crate continues to forbid unsafe code.
- Preserve separate included/configured/historical facts and explicit unknowns.
  Candidate rules require pinned revisions, scoped variants and prerequisites;
  production metadata remains draft. Hypothetical reviews in tests are not human
  approval. Review records bind each source ID to its exact revision.
- A dedicated private path type redacts Debug/serialization. Only the local
  registration envelope retains the path supplied by the user. Raw launch commands,
  unknown environment fields and unrecognized version labels are discarded on
  persistence/export. Detailed grammar, limits and compatibility are in `phase1.md`.
- Use JSON Schema `v1`, deterministic text/JSON golden outputs and documented
  status exits: 0 completed, 1 internal/output error, 2 usage/registration error,
  3 partial, 4 blocked and 5 aborted. The latter two await Phase 2.
- The next host-collection boundary is specified in `phase1.md`; implement it with
  its first guarded collector instead of adding an unused generic command runner.
- Phase 1's engineering slice passed the complete shared validation gate: 24 tests,
  strict Clippy, schema/golden checks, documentation, unprivileged CLI smoke checks
  and dependency checks with no warnings. `scripts/dev.sh` passed from outside the
  repository and launched the new CLI help. Human source review remains outstanding
before the plan's real-recommendation milestone.

## 2026-10-31 — Phase 2 guarded collection

- Use object 0.40.0 for PE headers, normal imports/exports and resource location,
  with a bounded fixed numeric version decoder. The earlier pelite export-alignment
  failure is not worked around with unsafe features.
- Add `inspect` and a separate `static_inspection` v1 envelope. Existing registrations,
  assessments and production draft-rule gating retain their Phase 1 contract.
- Bootstrap from the manually registered physical root. Reject symlinks rather
  than canonicalizing game paths before preflight. Admit each descriptor-relative
  open through the same mutex that publishes guard aborts; pass the opened file
  to a re-executed worker through stdin.
- Keep process inputs private, same-real-UID and allowlisted. Procfs polling,
  host-visibility heuristics, PID/start-time identity and partial symlink insight
  have unit and live synthetic coverage. Real launcher chain verification remains
  pending and appears in every inspection report.
- Workers have cleared environments, no-new-privileges, resource limits, bounded
  stdout, timeouts, a separate process group and parent-death termination. Hold
  the unreaped leader until group cleanup to avoid signaling a reused PGID.
- Export only enumerated library/symbol vocabulary, numeric metadata and hashes.
  Preserve unknown runtime use and fork identity. Files changed/replaced during
  inspection contribute no accepted evidence.
- Test settings via the real CLI, deterministic PE mutation/truncation inputs,
  worker faults and lifecycle checks. See `phase2.md` for measured results and
  the scope of the synthetic tests; no real game binary was inspected.
- Defer optional syscall sandboxing and privileged detection accelerators. The
  MVP baseline stays unprivileged; kernel-stall and polling limitations are explicit.
- Include test dependencies and the separate fuzz workspace in the dependency
  gate. A version-scoped NCSA permission covers libfuzzer-sys 0.4.13's permissively
  licensed runtime only. Allow the permissive MIT-0 variant used by the schema
  validator's development-only dependency; the application remains MIT and does
  not link the fuzzer.

## User clarification — automatic collection is the normal workflow

- The manual inputs in Phases 1/2 are development scaffolding and optional fallback
  interfaces. The user should select a discovered game and get automatic read-only
  collection and assessment, rather than manually entering settings, runner/GPU
  details or component versions. Phase 3 and the MVP completion criteria explicitly
  require that workflow and the integration of collected evidence.
- Facts that cannot reliably be inferred remain unknown with a source/coverage
  explanation; completing a manual form is not required to use the tool.
- The user's Space Marine 2 executable inspection initially hit the 64 MiB limit.
  That run collected no binary evidence. Guard completion and usable file results
  are reported separately. The bounded large-file follow-up below resolves that
  executable's size blocker.

## Bounded large-file follow-up

- Retain `object 0.40.0`, but route file and fuzz parsing through a bounded
  demand-read cache. Reject oversized reads before allocation, count overlapping
  ranges separately, and keep budget/I/O failures sticky when the upstream parser
  tolerates optional-table errors. No new dependency or executable mapping.
- Admit files through 1 GiB, with 64 MiB total cached payload, 4,096 parser reads,
  and two complete SHA-256 passes in 64 KiB chunks. The ceiling bounds total work;
  unusual PE layouts and slow storage can still reach parser/time limits.
- Keep the guard and all worker resource limits. Optimize the `sha2` dependency
  in local debug builds: the unoptimized compression loop exhausted the existing
  CPU limit on a 96 MiB fixture; the optimized dependency passes through 1 GiB.
- Continue to require an automatic, sourced assessment in Phase 3. Large-file
  inspection does not turn included references into configured/runtime facts.

## 2026-10-31 — Phase 3 automatic collection

- The user explicitly approved identity/index reads while games run. Mixed
  launcher indexes are projected to IDs/titles/installation paths; settings are
  reread only after selecting a game and starting its continuous target guard.
- Add `discover`, `analyze GAME` and `integrations`, with separate native/Flatpak
  policies, private atomic policy persistence and one automatic-assessment envelope.
  Manual registrations remain create-only; automatic fallback uses their paths.
- Use bounded read-only configuration access, duplicate-key rejection, restricted
  YAML/VDF grammars, file-content/identity rereads and explicit source/coverage gaps.
  No launcher, script, inspected library or probe command is executed.
- Use the planned limited-reading cut line for Lutris and Heroic. Steam account
  disagreement, automatic compatibility defaults, named/floating Faugus runners,
  arbitrary wrappers and unknown versions remain unresolved rather than guessed.
- Automatically select bounded game/prefix/runner candidates and share the
  existing PE worker/guard path. Numeric versions, roles and included references
  never establish runtime use or exact component revision.
- Keep tool and narrow Unreal configuration declarations separate from effective
  rule facts. Multiple detected GPUs do not establish the GPU selected by a game.
- Verification: 64 Rust tests, full code/dependency gates, automatic CLI lifecycle
  checks, existing large-PE checks and fuzz-target compile-check passed. The local
  Space Marine 2 automatic run produced 14 usable binary results from 15 attempts;
  one candidate was malformed. Real launcher startup-chain coverage and human
   recommendation-rule review remain outstanding. See `phase3.md`.

## 2026-10-31 — Phase 3 collection and presentation follow-up

- Resolve Steam compatibility choices from a bounded local appinfo projection,
  preserving higher-priority uncertainty, native-app behavior and ambiguous
  installations. Record a declared choice separately from installation discovery.
- Interpret only literal bounded wrapper chains. Resolve GOverlay configuration
  relative to the configured wrapper, apply researched export gates in chain order
  and retain independently collected launcher runner/prefix declarations even when
  a wrapper is opaque. Never execute wrappers or inspect their process memory.
- Separate Steam support tools from game selection. Label Lutris filename-derived
  titles explicitly. Preserve registration records and normal automatic selection.
- Replace Rust debug formatting in automatic/discovery text with readable values,
  provenance, unknown/unspecified explanations and per-file parser-limit wording.
  Keep machine-readable evidence and production human-review gates.
- Verification: full validation passed with 77 Rust/schema tests and 113 ms
  synthetic automatic cancellation. The guarded local assessment resolved the
  configured wrapper/runner and produced 20 usable binary results from 21 attempts;
  registration bytes and timestamps were preserved. Real launcher startup-chain
  validation remains open.

## 2026-10-31 — Lutris duplicate-entry correction

- The user's Lutris UI showed two entries while YAML-only discovery showed three.
  One WoW entry was installed but belonged to Lutris's `.hidden` category. Same-title
  configurations pointed to different executables, so title or filename timestamp
  deduplication could select the wrong installation.
- Treat installed Lutris library rows as the authority for configuration membership
  and display names, honoring the normal UI's hidden-category exclusion. Preserve
  distinct visible installed entries with equal titles, ignore orphan files and
  revalidate membership/visibility before selected-game settings reads.
- Add pinned rusqlite 0.40.2 with bundled SQLite for bounded read-only in-memory
  copies. Original files are opened only through the existing host boundary; no
  SQLite filesystem connection, recovery, sidecar creation or extension loading.
  Reject visible journals/WAL and unsupported/changing databases. Keep config-only
  fallback explicit and limited to a genuinely absent index.
- Verification: the local list now matches the two visible Lutris entries and
  contains 18 selectable entries overall. Eight checked source/registration files
  retained bytes and timestamps. All 85 Rust/schema tests, full validation and the
  updated fuzz-workspace compile passed; synthetic cancellation measured 111 ms.

## 2026-11-01 — DXVK-NVAPI release-aware assessment

- The user's 0.9.3 news request motivates a small built-in release-reference catalog.
  Verify official 0.9.2/0.9.3 archive digests and identify each inspected NVAPI copy
  by exact file hash, size and architecture. Custom/forked bytes and numeric PE
  versions alone remain unidentified. Preserve game/prefix/runner provenance.
- Add modern Proton NVAPI/DXVK/VKD3D directory layouts and prioritize NVAPI across
  both architectures before existing six-file prefix/runner caps. Preserve the
  continuous guard, parser limits, explicit truncation and 32-file total ceiling.
- Collect a narrow environment allowlist in existing launcher/wrapper order.
  Keep literals source-labelled and private values omitted. Driver spoofing is
  not real-driver evidence; a nonempty layer-disable value includes `0`.
- Report OMM and both Vulkan Reflex paths with version-scoped prerequisites.
  Require winevulkan/application enablement for the layer-free path; driver branch
  alone establishes neither device extensions nor a reason to remove a layer.
  This is informational context; recommendations remain insufficient-basis and
  production advice still requires human-reviewed rules.
- Advance automatic reports to v2 for the required `nvapi` section, retaining the
  historical v1 schema and rejecting older reports in the current typed reader.
- Verification: all 92 Rust/schema tests and full validation passed; synthetic
  automatic cancellation measured 112 ms. All five official DLL fingerprints
  matched through real guarded inspection. The local assessment collected 26/27
  usable binaries and four unmatched NVAPI candidates, preserving registrations.

## 2026-11-01 — Phase 4 history slice

- Add explicit `snapshot save/list/show/compare/mark/reassess` operations. Saving
  uses normal automatic discovery and continuous guarded collection; subsequent
  history operations use stored evidence only, including while a game runs.
- Store snapshot v1 with its automatic v2 report as immutable canonical JSON,
  identified by SHA-256 of the capture. Retain original timestamps, guard outcome,
  source references and catalog versions. Reject unsupported schemas explicitly.
- Match comparisons by discovered game key, profile `automatic` and a random
  per-XDG-data local-instance token. The token is not hardware identity; copied
  data retains it. Reject mismatched keys rather than guessing installation matches.
- Compare source-labelled configuration, system facts, coverage and knowledge.
  Match binary inventory by area/role/hash multiset and copy count, ignoring
  anonymous scan slots, inode replacements and capture timing. A setup-field
  difference can reflect newly available evidence; it does not establish causality.
- Keep mutable user-experience marks in XDG state, separately from XDG data
  snapshots. A worked-well mark records no recommendation or rule approval.
  Reassessment applies current catalogs to stored facts and preserves the original.
- Reuse existing dependencies. Private descriptor-relative, bounded history reads
  and synced atomic no-replace publication protect immutable records; marks use
  atomic replacement. Read-only commands create no missing directories.
- Retain analysis exit codes for capture; successful history reads/marks return 0,
  while limited stored-evidence reassessment returns 3. Full IDs are required.
  See [history](history.md) for limits, schema contracts and verification.
- Verification: all **104 Rust/schema tests** and the full gate passed, followed
  by strengthened snapshot/mark write-boundary checks. The local trial retained
  a 26/27 partial capture and a separate missing-insight abort; history comparison
  and reassessment passed, preserving three personal registrations.

## 2026-11-01 — Native Linux and Steam runtime follow-up

- The user's CS2 report exposed a case mismatch: `SteamLinuxRuntime_sniper` did
  not match normalized appinfo keys. Resolve built-in names/aliases consistently
  and distinguish the declared Linux runtime from Windows compatibility tools.
- Retain explicit launcher-selected platform and runtime/dependency metadata.
  Custom-tool OS declarations come from the same read as the selected path;
  installed runtimes, generic custom names and stray Windows DLLs are insufficient
  to establish a platform. Keep unknown/ambiguous choices and opaque wrappers explicit.
- Scope native reports to supported configuration/runtime/system evidence. Do not
  present Windows-only rules or generic NVAPI release information as native advice.
  Native ELF/script inspection remains a named gap, with a partial assessment.
- Accept literal argument-only Steam options without treating argument-shaped
  assignments as environment overrides. Continue rejecting shell evaluation and
  unknown wrapper forms. CS2's actual unresolved wrapper remains a coverage gap.
- Extend automatic v2/reassessment v1 with optional execution metadata. Earlier
  snapshots round-trip without new fields or changed IDs; captured native scope
  carries through comparison/reassessment. Scope changes do not imply catalog changes.
- Verification: **111 Rust/schema tests** and the full gate passed. Local CS2 now
  resolves native Linux/Sniper, while Space Marine 2 retains 26/27 binary results
  and records Steam Runtime 4 as its Windows runner's dependency. Two earlier
  snapshots and three registrations retain bytes/modes/timestamps. See
  [native verification](native-linux.md#verification-2026-11-01).

## 2026-11-01 — Report scope cleanup after local review

- Treat Unreal configuration locations as optional probes, without inferring
  engine identity or required files. Quiet absence does not hide actual read or
  parse failures; overall game-settings applicability remains unknown.
- Show a directly selected Steam runtime once, retaining separate runner and
  runtime-dependency declarations for Windows compatibility. New native captures
  omit the PE delayed-import gap. Text includes the Unreal source only when
  referenced by collected observations or gaps; stored source catalogs remain intact.
- The code-validation gate passed with **112 Rust/schema tests**, strict Clippy,
  formatting, rustdoc and guarded CLI/lifecycle checks. Rebuilt local CS2 and Space
  Marine 2 reports passed the output checks with completed guards and partial
  coverage (exit 3); Space Marine 2 retains 26 usable binaries from 27 attempts.

## 2026-11-01 — Phase 4 same-setting rule resolution

- Multiple rules may address a setting while retaining unique IDs and complete
  source/review provenance. Their strongest-to-weakest presentation order uses
  the weakest required source, with equal-strength ties and stable rule-ID ordering.
- Compare concrete proposed values rather than recommendation labels. Reviewed
  disagreement or unresolved applicable evidence withholds final advice; strength
  does not pick a winner. Draft and known-inapplicable rules do not provide advice
  or veto an applicable reviewed rule. Production rules remain draft.
- Keep original rule assessments/reasons, plus explicit withheld candidates and
  related rule IDs. Optional policy-versioned resolution metadata preserves older
  snapshots' canonical IDs; reassessment uses captured facts and current policy.
- Full validation passed with **120 Rust/schema tests**. Local CS2/Space Marine 2
  assessments completed under their guards; legacy snapshot reassessment and
  personal-registration preservation passed. See [policy and verification](rule-resolution.md).

## 2026-11-01 — First reviewed automatic recommendation

Historical decision, superseded by the withdrawal below. Its source-applicability
and useful-recommendation acceptance claims are no longer current.

- Prioritize actual setup decisions over infrastructure-only milestones. The local
  product acceptance test previously yielded zero actionable recommendations.
- Per explicitly approved a narrow exclusion: keep standard VKD3D while saved
  frame generation is enabled, because the exact bundled low-latency revision
  documents no frame-generation support. Explicit enablement receives manual
  disable advice; absence receives scoped keep-default advice without claiming
  inherited/script overrides are absent. The three initial rules stay draft.
- Identify the runner entry script separately from the whole runner. Identify the
  alternate DLL set by exact official-archive hashes, sizes and architectures,
  separately from the effective prefix copy. Embed the references for offline use.
- Collect Space Marine 2's versioned JSON saved Boolean from one unambiguous account
  directory under the selected prefix. Preserve Boolean-only semantics; no guessed
  frame-generation variant, selected GPU or runtime state is needed for the
  source's blanket incompatibility. Discard account IDs and unrelated values.
- Fresh automatic text/JSON runs produced one supported `keep_default` result,
  with completed guards and 30/31 usable binaries. The advice is compatibility
  guidance, not a demonstrated FPS gain. See [evidence and scope](space-marine-2.md).
- All validation checks passed with **128 Rust/schema tests**. Existing local
  snapshots load/reassess without new invented facts, and their bytes/modes/timestamps
  and all three personal registrations were preserved.

## 2026-11-01 — Automatic legacy Goverlay chain and CS2 settings

- The user correctly identified an application gap: Steam launch options were
  already collected, but the legacy `fgmod → dlss-swapper → game-performance`
  grammar was unsupported. This information belongs in ordinary automatic
  assessment; users should not have to provide it to a diagnostic.
- Recognize the ordered wrapper declarations and project the selected generated
  script's allowlisted literal exports. Do not resolve bare commands through an
  assumed PATH, execute wrappers, or treat script text as an effective environment.
  Independent literal exports survive an omitted dynamic export line.
- Add a single-account CS2 saved-video collector for format 16. Report resolution,
  VSync and sourced low-latency mode labels, retaining saved versus runtime semantics.
- The real `discover → analyze` workflow now obtains the three wrappers, 3072×1728,
  VSync off, saved low-latency mode 2 (on + NVIDIA Boost) and selected Goverlay
  exports in both text and JSON. The process guards completed.
- This is a verified collection improvement, not a second production recommendation.
  Any CS2 advice still needs its own source/applicability review. See [coverage](cs2.md).

## 2026-11-01 — Withdraw the saved-frame-generation recommendation

- The user challenged whether the Space Marine 2 message was evidence-driven and
  whether its explanation confused game integration with a frame-generation conflict.
  Audit confirmed that the template was conditionally triggered by real collected
  files, but that v1 omitted game-integration and graphics-API prerequisites.
- The pinned source separately requires Reflex or waitable DXGI swapchains and
  lists frame generation as unsupported in that fork revision. Collection did not
  establish active integration, lack of game support, or a game-specific failure.
  Tests verifying that a rule fires do not validate the rule's applicability.
- Suspend the recommendation in catalog 0.2.1. Its v2 candidate adds explicit
  D3D12/game-integration gates and has no active review approval. Retain the source
  references and collected facts. Historical v1 review/output remains historical;
  current assessment and offline reassessment must withhold the actionable advice.
- Withdraw the earlier useful-recommendation acceptance claim. A genuine applicable
  setup recommendation is still an unmet product goal; a successful test count is
  not a substitute. See [the audit](space-marine-2.md).

## 2026-11-01 — Refocus on setup decisions and comparable experience

- The user confirmed that finding settings and giving practical advice is the
  application's purpose. Infrastructure completion must not substitute for this
  acceptance criterion. Research and source-scoped recommendations take priority.
- Advice can use documented semantics and context-dependent experience, with
  explicit limits. It need not wait for local gameplay measurements to recommend
  a documented baseline or offer a conditional, reversible trial.
- Add a versioned game/setup advice catalog, structured manual actions, relevant
  case comparisons and precise per-decision blockers. Preserve source/review
  gates, runtime uncertainty and immutable historical captures.
- The user selected **Review report first** for the initial CS2 low-latency/native
  cleanup and CachyOS NVAPI/Space Marine 2 upload-heap candidates. They remain draft;
  an explicit `--preview-advice` reveals proposals without publishing them.
  See [the report contract and next decisions](advice.md).

## 2026-11-01 — General deterministic advice and declared network lookups

- The user clarified that advice must generalize from each game's collected
  setup. Game-specific configuration readers and researched exceptions are
  useful, but a growing collection of hardcoded per-game recommendations is not
  the intended core. Installed Proton variants/versions and their component
  environment variables should supply reusable context.
- Correct the earlier network requirement: the user explicitly said that
  network access was never a limitation they wanted and is acceptable when
  declared. This corrects the recorded requirement; it is not approval for
  telemetry or private configuration uploads.
- The user rejected an LLM-assisted core. The selected approach is deterministic,
  version-aware lookup and assessment, fully useful without an LLM. Optional AI
  belongs to a separately decided future feature.
- The user agreed to this direction. The
  [written design](superpowers/specs/2026-11-01-deterministic-advisor-design.md)
  records proposed implementation choices for separate approval. No product-code
  change or new recommendation approval is implied by this documentation update.

## 2026-11-01 — Correct the low-latency-first scope narrowing

- The user explicitly challenged the continued focus on low latency: the intended
  scope is broadly all VKD3D environment variables and Proton settings for the
  installed versions. The original incident is background, not the product's
  feature boundary.
- Remove the design's mandatory low-latency first milestone. Account for the
  complete supported source setting surface, including composite tokens, and
  evaluate it through reusable component/setup rules across setting categories.
- Knowledge coverage and actionable advice are distinct: every discovered control
  needs explicit coverage/status, while diagnostic/internal/path controls need
  appropriate classification and unsupported conclusions remain withheld.
- Useful real decisions remain the acceptance goal. A handful of latency tips or
  cleanup rules does not satisfy the required breadth. Existing draft proposals
  remain unapproved; this correction changes the design scope, not their status.

## 2026-11-01 — Assess broadly, weight findings, present selectively

- The user reiterated that coverage should be as broad as possible: every
  potentially impactful setting should be evaluated and weighted even if it is
  not shown to the user. Proton/VKD3D and low latency are examples within the
  whole-setup goal, not ceilings on that goal.
- Record this as the governing requirement at the start of both PLAN.md and the
  design. Cover game, launcher/tool, compatibility/runtime, graphics-component,
  driver/system and display settings and interactions where relevant.
- Separate assessment, impact/priority weighting and presentation. Summary
  filtering must not skip checks; detailed results retain assessed findings and
  reasons for their priority/suppression. Coverage records missing, unsupported
  and unfinished evaluations explicitly rather than treating them as low impact.
- Weight applicability, impact, evidence, interactions and goal-dependent
  tradeoffs without inventing gains or overriding conflict/applicability gates.
  These are design requirements; the current narrow implementation does not yet
  satisfy them.

## 2026-11-03 — Native desktop tracer and supported activation

- Adopt the exact optional GTK/Adwaita graph and scoped target-lexicon exception
  approved in [the dependency record](desktop-dependencies.md). Both CLI targets,
  report schemas, collector and cleared-environment inspection worker stay intact.
- Dispatch the self-worker before graphical initialization. Prefer Wayland, respect
  GDK_BACKEND, and identify the opened GDK type rather than infer it from the session.
- Use GTK ListView/SingleSelection with a visible native button per installation;
  the button's documented `list.activate-item` action opens the full-key workspace.
  Native button Enter/Space/click never submits assessment; only Assess does.
  The private-bus observer resolves button role plus `click`, not a title label's
  unrelated text actions or an assumed ListBoxRow Action interface.
- This synthetic tracer passed default/strict host Wayland and separate Xvfb-X11
  positives, strict unavailable-Wayland rejection, accepted PE evidence, privacy and
  unchanged fixtures. It is not installed-menu, human keyboard/screen-reader,
  whole-setup or source/recommendation acceptance.
- API references checked 2026-11-03: [GTK ListView](https://docs.gtk.org/gtk4/class.ListView.html),
  [Button activation](https://docs.gtk.org/gtk4/signal.Button.activate.html),
  [AT-SPI Action](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.Action.do_action.html).
  Bindings remain pinned to gtk4 0.11.5/v4_12 and libadwaita 0.9.2/v1_5;
  no upstream implementation was copied or additional package installed.

- After the committed tracer passed its repeated Wayland/X11/dependency feedback
  gate, extract the same bounded service to `workspace` and feature-gated widgets
  to `desktop`. Five ordered setup areas distinguish findings, available evidence
  and recorded gaps. Each gap has one owner or a safe Report-wide limits fallback;
  unrecognized labels are withheld, not copied from arbitrary report strings.
  Preserve the original typed capture privately for later detail/parity work.
  This is the initial five-area slice; full session continuity, progressive detail,
  adaptive layout, installation and human acceptance remain in later plans.

## 2026-11-03 — Shared early inspection dispatch

- Both CLI aliases and the desktop now call `inspection::dispatch_worker` with
  the original OS arguments before Clap or any GDK/GTK/GIO setup. Recognized
  malformed/non-Unicode worker requests fail closed; ordinary arguments retain
  their original parser. The descriptor protocol, parent identity, cleared child
  environment, current-executable supervision and all resource limits are unchanged.
- Three-binary tests require accepted synthetic PE evidence and its exact SHA-256
  from an unlinked read-only descriptor with no environment, not rejection alone.
  Separate real-guard tests reject synthetic desktop-name lookalikes; no desktop
  basename exemption was added. Real procfs cases are serialized against this
  test target's short-lived workers, and worker panic hooks remain child-scoped.
- These contracts supplement the production native collection tracer, not replace
  host-Wayland or installed/human acceptance. No dependency/schema change or new
  collection capability is introduced.

## 2026-11-03 — Collector-owned progress and independent terminal delivery

- Add nonserialized `AnalysisStage` observers; existing `discover`/`analyze` and
  private test callers delegate with no-op observers. Emit at discovery entry,
  before installation resolution and guard start, at admitted evidence work,
  and after guard finish before evaluation. Blocked/changed identity paths never
  claim evidence collection. Guard admission, Partial fallback and interrupted
  action withholding remain authoritative.
- Workspace progress uses a coalesced try-lock slot carrying full owner key and
  attempt token. Contention drops a stage rather than waiting; terminal outcomes
  use their own bounded reliable channel and are drained first. No callback can
  grant permission or replace the guard. Observer API callers must return promptly.
- Show exact work labels, one neutral native spinner and a separate monotonic
  elapsed label. Clock sampling is at most once per second, including terminal
  delivery; the most recent eligible sample freezes at delivery. No stage timer,
  percentage or ETA is used. Native status-role label changes and busy state use
  the existing API floor; elapsed ticks are outside the accessible status node.
- Share existing collection citation metadata crate-privately, with a pinned
  pre-plan serialization digest and order test. No citation/schema values change.
  Host-Wayland and separate X11 synthetic tracers additionally check frozen
  terminal time while navigating accepted PE evidence. Human/Orca usability,
  installed delivery and later session/detail/layout plans remain unaccepted.

## 2026-11-03 — Explicit installation-keyed library navigation

- Extract `LibraryView` without replacing the proven native ListView/button
  activation path. Its signals carry complete public keys; list positions only
  resolve an object. A toolkit-independent `WorkspaceSession` handles focus,
  activation, Library restoration and explicit submissions. Startup selects none,
  including a one-installation library; only Assess emits an assessment request.
- Join summaries to their typed discovery instances, validate the complete key
  and instance/launcher/type combination, and reuse the collector's title filter.
  Sort by safe title, launcher/type and full key, never title/store-ID deduplication.
  Wrapping plain-text rows, tooltips and accessible labels share that identity.
- Keep the native list and its full-key focus/scroll anchor across navigation;
  pending, empty and failed discovery have separate fixed copy. No mandatory
  settings form, private-path disambiguation, schema change or new package.
  Current gtk-rs docs and the pinned v4_12 APIs were checked. The post-extraction
  host-Wayland default/strict tracer passes real explicit assessment and accepted
  PE evidence; all-state native layout and human/Orca acceptance remain separate.

## 2026-11-03 — Safe library refresh and private backend ownership

- `workspace::jobs` owns `ProductionBackend` and every private `Game` handle.
  Construction-time `Backend: Send` injection accepts only public discovery and
  automatic-report DTOs; the default remains existing production discovery and
  guarded analysis. Manual registrations still supply paths only. No policy editor,
  lock removal, saved-assertion import or alternate worker path was added.
- Bound requests and terminal delivery separately. Admission remains occupied
  until terminal drain, rejecting busy submissions instead of queuing. Validate
  the full available key before submission and again against private handles;
  reject a backend report belonging to a different installation. Root/membership
  and process-guard checks remain the existing collector's responsibility.
- Refresh retains previous rows, original issue/source distinctions, integration
  detection/policy labels and support-tool exclusion counts, including an empty
  library. A successful result replaces availability by exact key. Failure or
  disconnection preserves the previous discovery generation with fixed stale
  copy; unknown raw source/instance labels remain visibly withheld.
- Retain reports per full key in memory across library refresh. Vanished or
  invalid targets stay readable, but cannot assess until successful rediscovery.
  Never substitute a same-title installation. This is not persistent history or
  the later finalized-report/latest-attempt continuity policy.
- GTK mutations use a reducer snapshot, avoiding reentrant mutable-borrow failures
  from native focus callbacks. Returning to Library restores the real row button
  by full key; refresh does not move focus away from header/other-page controls.
  AT-SPI global FOCUSED is not GTK's logical focus inside an inactive toplevel:
  tests must not activate host windows to manufacture that precondition. Human
  keyboard/Orca acceptance remains separate from synthetic action driving.

## 2026-11-04 — Attempt outcomes and in-session result continuity

- Separate discovery, serialized operation, latest attempt, last finalized report
  and viewed result. Tokens and full keys route progress and terminal delivery;
  mismatches, repeats and regressive stages cannot relabel or finish other work.
  A successfully projected envelope is usable independent of its finding/gap
  count. Only Partial/Completed with Completed monitoring and no contradictory
  guard reason replaces the finalized slot. Inconsistent combinations retain
  both typed statuses and diagnostic copy, never a successful-result inference.
- Preserve the original report behind an immutable Arc through blocked, aborted
  and failed retries. Retained interrupted payloads and no-payload service failures
  are distinct. Withhold interrupted recommendation text even for an inconsistent
  injected envelope; do not mutate captured report bytes or merge previous facts.
  The UI uses exact reason-specific recovery and explicit Retry, not exit watching.
- Keep one reading reference and bounded anchors alongside latest/finalized slots,
  not a browsable attempt archive. An arriving result opens only while following
  its attempt; otherwise existing detail widgets, selection and reading context
  remain, with a same-key View new result action. Start/wall time, monotonic duration
  and assessment numbering are local session metadata, not serialized timestamps.
  Discovery does not increment the assessment number. No persistence is added.
- Put attempt/status/navigation inside the reading scrollers, retaining reachable
  header actions and Library while collection is busy. Add the minimal native
  System/Light/Dark popover needed to keep Appearance usable during work; it only
  changes application StyleManager state and has truthful unsupported-System copy.
  Full adaptive/theme/focus/Orca acceptance remains owned by the later UI plan.
- This is Task 1 implementation, not native acceptance: required host-Wayland
  verification needs a newly coordinated visible batch. X11/fake contracts cannot
  replace it. Safe-close/worker-lifecycle work is Task 2 and must not start before
  the Task 1 gate passes. Existing worker dispatch, limits, process visibility and
  collection protections remain unchanged; no package or schema change is made.

## 2026-11-04 — Verified continuity and safe-close work in progress

- The separately authorized Task 1 host-Wayland default/strict tracer actually
  passed both cases (accepted PE, unchanged fixtures). Its implementation remains
  the original checkpoint commit; the evidence record establishes GREEN without
  rewriting history. That authorization is consumed, not reusable for Task 2.
- Route close and Ctrl+Q through one native close handler. While busy use the
  actual operation's AdwAlertDialog (1.5): Keep assessing / Keep discovering is
  both default and Escape response, with Quit application the sole destructive
  response. Do not stack dialogs. Safe dismissal leaves the service, receiver
  and guard alive, restoring an eligible initiating control when the dialog closes.
- Explicit active quit removes the native polling source and exits the process.
  It is not cancellation by receiver detachment. Rust Drop does not execute on
  this path, and the exiting parent does not reap its child: the unchanged
  inspection parent-death signal and parent-identity checks are the boundary.
  Idle close retains the service until after the native main loop, then closes
  its channels and joins its idle thread to release resources normally. Active
  finish_idle returns ownership unchanged; no thread join blocks a widget signal.
- The new lifecycle/guard profiles run the real production executable, private
  D-Bus/AT-SPI and synthetic stores, with explicit actual-backend proof. Observe
  only its task-tree children; verify worker PID/start, parent/group and executable
  identity before using pidfd signals. The observer is a child subreaper, so its
  reaping after app death is not misattributed to the app. Only owned synthetic
  helpers/workers are stopped or terminated. Source fingerprints and inotify
  watches protect the bounded fixture selections, not arbitrary in-flight kernel
  I/O or unverified launcher startup chains.
- Task 2 is **not GREEN**. X11 guard passed 7/7, but the latest X11 lifecycle run
  passed 5/6 with discovery-dismissal AT-SPI traversal failing after an earlier
  pass. The repair-attempt limit stops further fixes in this execution. Host
  Wayland lifecycle/guard, actual keyboard/default/Escape/focus/overflow usability,
  and the quit-error backstop remain pending. Do not authorize a visible batch
  until the remaining local fixture issue is resolved; X11 cannot replace Wayland.

## 2026-11-04 — Focused lifecycle observer and failure-path repair

- Native accessibility export is not an atomic snapshot of a transition. Wait for
  the confirmation heading **and both native response controls**; on Keep, observe
  the confirmed dialog branch leaving its pre-existing owned ancestor instead of
  recursively reading destroyed descendants. Incomplete child lists never prove
  dismissal, and unexpected API failures still propagate. Keep discovery must
  produce later opens of the unchanged synthetic registration inode before the
  second discovery-specific close; explicit quit must end those opens.
- The task-child observer can see the exact launched parent image between fork
  and exec. That known, ownership-checked phase may wait within the existing
  deadline, but cannot receive worker pidfd handoff or signals. The full worker
  argv, executable, parent, process group, start identity and hardening checks
  remain required. Other child images/arguments remain errors.
- A required missing positive or prerequisite is **unavailable**, never a passing
  unittest skip. It is excluded from exercised counts and forces nonzero exit.
  Setup failures emit summaries too; unexpected setup errors remain failures plus
  unavailable unexecuted cases. Expected guard/backend rejection is exercised
  negative evidence, not unavailable positive evidence. Typed GLib diagnostics
  expose only allowlisted domains, bounded numeric codes and trusted locations.
- The standalone parent-death regression now owns the descendant by validated
  pidfd before killing its parent. Scoped subreaping plus RAII handles assertion
  unwinding; EOF lets the immediate helper run its cleanup before handoff. An inert
  stopped orphan tests the failure branch without disabling production PDEATH.
  Its independent emergency cleanup runs after the oracle so fail-direction tests
  cannot leave helpers behind or manufacture a pass.
- This authorized continuation changes only test/observer ownership, not product
  startup, guard limits or dispatch. Detailed failed/passing controls are retained
  in `.planning/debug/lifecycle-discovery-dismissal.md`. It does not close Task 2,
  establish Wayland acceptance or satisfy native keyboard/focus/backstop checks.
- Measured continuation outcome: isolated lifecycle passes **6/6**, but the guard
  suite is **6/7** because its positive tracer raises typed AT-SPI IPC during
  Library refresh. The shared non-GUI gate and cleanup controls pass. This is a
  new retained local blocker, not permission to swallow child-count exceptions,
  rerun until green, or schedule the host batch. Task 2 remains WIP.

## 2026-11-04 — Coordinate observation with native library refresh

- The retained guard failure's committed line maps to `get_role`, not child count.
  A controlled real refresh reproduces its `atspi_error/1` signature on an owned
  generation label after its responsive parent has replaced it. Allowlisted
  diagnostics classify that reproduction as object-not-exists; a separate owned
  live-node timeout has the same domain/code but its parent still lists the node.
  Neither the typed code nor DEFUNCT alone identifies the cause. Historical
  payloads omitted from logs cannot be reconstructed retroactively.
- Avoid reading disposable coverage during this explicit transition. Capture the
  existing owned generation, parent and stable Refresh control before activation;
  observe positive old-generation removal, then native Refresh sensitivity, before
  a new full privacy-checked tree read. Production submit disables Refresh before
  replacing coverage; terminal delivery renders coverage before enabling it.
  Require one new completed numeric generation, not the old generation with a
  Previous discovery suffix. Use one existing state deadline for the whole wait.
- No API exception is caught or retried, and no production renderer, guard,
  worker, cleanup budget or action is changed. Controlled reversion reproduces
  the removed-object failure; reapplication passes; a real pidfd-owned live-app
  timeout remains fatal. Preserve all prior worker/accounting/identity controls.
  Final artifact-bound local evidence and remaining host/manual limits are kept
  in the debug session; this does not mark Task 2 or the phase complete.
- Actual final normal-build X11 batch: repaired guard-positive passes, but lifecycle
  is **6 exercised / 1 failed / 0 unavailable** (strict worker argv admission) and
  guard is **7 / 1 / 0** (visibility-recovery text assertion). These newly retained
  triggers are not yet classified. Do not combine earlier passing cases into a
  claimed full pass, relax worker/guard checks, rerun unchanged, or request host
  windows. Aggregate acceptance remains rejected while preserving the independently
   demonstrated refresh repair.

## 2026-11-05 — Explicit ownership for publication diagnostics

- `diagnose_wayland_publication.py` is a test-only, hash-pinned, single-case
  observer, not product telemetry or native acceptance. Its optional configuration
  is passed explicitly through the existing private launcher/session/driver;
  ordinary driver callers retain their existing behavior. No global Popen hooks
  or source rewriting are installed.
- The diagnostic context lives inside the driver's temporary log and exits after
  owned application/worker cleanup. The nonblocking reader reduces stderr to
  bounded facts and fixed tokens in memory; it never accesses the sink. The owner
  joins/cancels the reader before publishing tokens and disposing the log. A live
  producer is not awaited for EOF, and missing EOF is fatal rather than completion.
- Reader, primary observation and secondary cleanup failures have independent
  finite stage/type records. Preserve the original primary exception; continue
  remaining owned cleanup after diagnostic cleanup errors. Never export messages,
  protocol payloads/IDs, paths, argv or locals. Validate closed schemas, context
  bounds, duplicates, provenance and failure/exit-code consistency at the outer
  transport; syntactically plausible prefixed output is not trusted automatically.
- Real-process regressions use inert synthetic emitters and a non-GI accessibility
  seam. They exercise actual driver cleanup, log/pipe/thread lifetime, error
  collisions, startup and incomplete-stream failures, fingerprints and reaping.
  Synthetic backend/frame tokens are not actual native presentation evidence.
- This repair was verified locally only, with zero native launches. Actual
  GTK/AT-SPI/Wayland collector integration and the product's missing responses
  remain unverified; the historical initiating error cannot be recovered from
  its lossy log. The required full host lifecycle remains 6/4/0 and Task 2 WIP;
  no manual keyboard/focus/Orca/visual/backstop or phase completion follows.
