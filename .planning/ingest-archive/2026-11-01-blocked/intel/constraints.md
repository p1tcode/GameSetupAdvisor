# Constraints

## Design for approval — Intent and agreed requirements
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: nfr
- content:
  ~~~~text
  DATA_JPoTCJh0_START
  Date: 2026-11-01

  Status: Design for approval. The direction is agreed; implementation details below
  are proposed technical choices. The current binary still uses embedded knowledge
  and makes no network requests.

  ## 1. Intent and agreed requirements

  GameSetupAdvisor should answer setup questions from the configuration and
  capabilities collected for a selected game. Useful advice is the product acceptance
  criterion. Discovering files, listing unknowns and passing software tests support
  that criterion but do not satisfy it.

  **Governing requirement:** assess as much of the selected game's impactful setup
  as possible, evaluate the relevant settings and their interactions, and weight
  the findings before choosing what to present. A short user-facing report must
  never imply a short list of settings checked. Examples, a particular subsystem
  and currently implemented collectors do not define the product's scope.

  The user confirmed:

  - The core must work completely without an LLM. Optional AI belongs to a later,
    separately decided feature; this work adds no AI provider integration.
  - Network access is acceptable when declared to the user. The earlier prohibition
    was incorrectly recorded as a user requirement and is superseded.
  - Knowledge should cover the environment variables of installed Proton variants
    and versions, with an understanding of their applicability and recommendations.
  - Coverage spans game configuration, launchers/profiles/wrappers, Proton/Wine,
    DXVK/VKD3D/NVAPI and other active graphics components, plus relevant hardware,
    driver, system, session and display configuration. The full Proton settings and
    VKD3D variable surfaces, including composite tokens, are parts of that scope.
    They are not a new ceiling replacing the earlier latency-only ceiling.
  - Every supported potentially impactful setting must be assessed even if its
    result will not be shown in the default report. Findings must be weighted by
    relevance, impact, evidence and tradeoffs. Unsupported evaluation is explicitly
    tracked rather than silently treated as checked, irrelevant or low impact.
  - General advice follows collected setup facts. Game-specific configuration
    readers and researched compatibility exceptions are useful supplements.
  - Maintaining an enormous hand-written per-game advice library is undesirable.

  Continue using Rust, the existing CLI/text/JSON interfaces, unprivileged read-only
  collection, manual changes only, private-path redaction and immutable history.
  The process guard still controls selected-game configuration and binary reads.
  No inspected library or adaptation script is executed. Included, configured and
  historically observed evidence retain their distinct meanings.

  The previous three real-setup proposals have **not** been approved. The withdrawn
  Space Marine 2 frame-generation exclusion also remains suspended.
  DATA_JPoTCJh0_END
  ~~~~

## Design for approval — Approach and architectural change
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: nfr
- content:
  ~~~~text
  DATA_JjZQUAHm_START
  ## 2. Approaches considered and decision

  | Approach discussed | Tradeoff | Decision |
  | --- | --- | --- |
  | Embedded, largely game-specific catalog | Simple offline reproduction, but duplicated rules and growing manual game/version maintenance | Replace as the primary architecture; retain existing historical captures |
  | Deterministic, version-aware lookups with reusable checks | Requires source adapters and reviewed semantics, but shares knowledge across every game using a component | Selected by the user |
  | LLM-assisted research layered over the checks | Could interpret unstructured reports, but adds inference dependence, cost and another source of unsupported claims | Deferred; not part of the core or this implementation |

  The chosen approach still needs domain knowledge. Automation can fetch data,
  extract recognized formats, identify changes and evaluate predicates. It cannot
  turn arbitrary prose or a variable-name match into a verified tuning rule.

  ## 3. Existing code and the architectural change

  At commit `b419a13`, `src/collection` provides guarded automatic facts;
  `src/rules.rs` evaluates three setting types with same-setting conflict resolution;
  `src/advice` adds four draft candidates and three older experience cases. Several
  advice evaluators explicitly gate on Steam app IDs. All knowledge is embedded.

  Keep the collection, provenance, action vocabulary, source references, review
  gates and snapshot machinery. Change the primary assessment inputs to normalized
  component capabilities and setting definitions. Game IDs belong in collectors,
  identity mapping and declarative compatibility supplements, not in general
  setting evaluators.

  The next implementation crosses collection identity, knowledge retrieval,
  assessment, prioritization and presentation. Its coverage is organized around
  the selected game's whole setup and installed component versions, beginning
  with the normal `discover` → `analyze GAME` workflow. Selecting a few interesting
  tuning variables or limiting the visible findings must not define what gets
  evaluated.
  DATA_JjZQUAHm_END
  ~~~~

## Design for approval — Knowledge ownership and distribution
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  ~~~~text
  DATA_n6qK9VvX_START
  **Proposed technical choice:** use upstream documentation/source plus small
  versioned definition packs distributed as static project release assets. An
  application-owned cache stores only requested releases and supporting evidence.
  No hosted application service, community-report mirror or complete local game
  database is required.

  The first delivery can use the embedded reviewed bootstrap with live upstream
  retrieval. Remote definition-pack updates are tested with fixtures until a
  project data release is published through the normal authorized release process.
  An unavailable pack endpoint falls back to that bootstrap and cached knowledge.

  There are two complementary inputs:

  1. **Upstream observations:** documented option tables, recognized literal option
     mappings, release metadata and component references at an identified revision.
     These populate the option inventory and evidence. Newly discovered options
     can be shown before their recommendation semantics are understood.
  2. **Reviewed definitions and checks:** normalized meanings, domains, defaults,
     prerequisites and reusable decisions. These carry explicit source bindings
     and publication review records. They authorize recommendations.

  A discovered name is labelled documented or code-referenced as appropriate; it
  does not automatically become a supported user-facing tuning option. New or
  unrecognized syntax is an adapter coverage gap, not evidence that the option is
  absent. An obsolete option may still be documented and must retain that status.

  Each supported release has a coverage manifest accounting for every documented
  setting and each statically identified environment/configuration control in the
  supported source formats. Composite token options have individual definitions;
  knowing the name `VKD3D_CONFIG` alone does not count as understanding its options.
  Record unrecognized source constructs as coverage gaps. Separate public tuning
  controls, compatibility workarounds, diagnostics, path controls and internal
  plumbing so an internal environment reference is not marketed as an optimization.

  The inventory must not be restricted to the current small configured-value
  allowlist. Expanding knowledge of public option names and semantics is separate
  from deciding which local values can safely be collected or exported. Sensitive
  path/credential values remain redacted or presence-only.

  Project maintainers own the small set of semantic definitions, parser adapters
  and general checks. Upstream projects own their documentation and fixes. A
  release update generates a reviewable semantic diff so changes can be reviewed
  once per component release rather than once per game. The application neither
  asks each end user to approve every assessment nor manufactures review approval.

  Human publication review continues to cover every source revision used for an
  actionable claim. A new revision can add inventory information immediately, but
  newly fetched text does not inherit approval from a previous release. Maintaining
  this boundary is part of the work, not a claim of maintenance-free automation.
  DATA_n6qK9VvX_END
  ~~~~

## Design for approval — Installed versions and source resolution
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  ~~~~text
  DATA_bHIOxGXN_START
  Initial source-provider families are Valve Proton, GE-Proton and Proton-CachyOS,
  plus their referenced DXVK, VKD3D-Proton and DXVK-NVAPI components. Use a provider
  registry so additional forks do not require new game checks.

  Resolve each installation to a family, release label/channel, identity method and
  upstream revision where supported. Read metadata through the existing permitted
  boundary. Resolve a public release label online through that family's release
  metadata; record both the installed declaration and the upstream resolution.
  The release lookup alone does not prove every local file is unmodified. Preserve
  the existing exact-script/artifact evidence when it is needed by a decision.

  Within automatic analysis, resolve the selected runner and its referenced
  components first. Extend context to other discovered installed runner releases
  through an explicit knowledge inventory/refresh operation. In the first delivery,
  that operation uses public release identities already present in permitted
  launcher indexes or previous guarded captures, and can fetch their upstream
  context without opening those runner directories. Labels remain declarations,
  not exact installed-artifact matches.

  **Proposed boundary, resolved in builder review:** there is no unguarded bulk
  runner-content inventory. Reading an unresolved runner's local version metadata,
  entry script or components requires selecting a game using that runner and
  entering the existing selected-game guard. With no selected game, only the
  permitted identity/index data and application-owned cache may be read. The
  all-installed context grows from those identities and guarded selections. A
  future bulk local-content scan would need its own agreed guard contract; it is
  not necessary for this first delivery. Do not scan all runner binaries on each
  assessment.

  Never apply current `main` documentation to an older installation. Floating
  aliases, custom builds and unresolved versions retain an explicit identity gap.
  They may still receive version-independent advice whose prerequisites are known.

  "All installed versions" is the coverage goal. Initial acceptance covers the
  recognized release formats of the three provider families, with per-release and
  per-setting coverage reported honestly. It does not claim universal parsing of
  arbitrary forks, patches or every environment read in every dependency.
  DATA_bHIOxGXN_END
  ~~~~

## Design for approval — Setting-definition schema
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: schema
- content:
  ~~~~text
  DATA_j0k99JNf_START
  A setting definition includes:

  - Stable setting ID, owning component and configuration names/aliases.
  - Source identity, checked date, applicable release/revision set and review.
  - Value domain, units, default expression and override/precedence rules.
  - Implemented, obsolete, ignored, unsupported or unresolved status, when justified.
  - Requirements involving execution platform, graphics API, hardware, component
    capabilities, game integration and interacting settings.
  - Decision semantics, tradeoffs and where a manual change belongs.
  - Impact dimensions and the evidence for their importance: compatibility,
    stability, performance/frame pacing, latency, visual quality, resource use and
    power, as relevant. Unknown impact is represented explicitly.
  DATA_j0k99JNf_END
  ~~~~

## Design for approval — Typed evaluation, actions and shared conflict resolution
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  ~~~~text
  DATA_3GXO74wp_START
  Defaults and requirements are typed expressions over known facts; they are not
  inferred by feeding documentation prose to a general interpreter. Implement a
  small closed vocabulary: equality, set membership, version-scope membership,
  presence, conjunction and explicit unknown results. Extend it when a sourced
  decision requires another operation. Catalog data never contains executable code.

  Adapters project normalized game, launcher/tool, renderer, driver, system and
  display facts while preserving supported declarations and their provenance.
  Examples include resolution/upscaling, feature selection, frame caps, allocation
  and cache controls, synchronization, DLL overrides, power policy and display
  mode. Similarly named but different technologies retain distinct capabilities.

  General checks evaluate the required facts only. An unknown graphics API can block
  an API-specific tuning decision while allowing a separately justified obsolete-
  variable finding. A wrapper declaration may support cleanup advice conditional
  on wrapper use without being promoted to an effective runtime value.

  Actions cover keep, set/enable/disable, remove an override and conditional trial.
  A trial must state the symptom/goal, evidence limits, preserved settings and undo
  step. The tool does not invent user goals such as maximum FPS versus minimum
  latency; goal-dependent advice exposes that choice explicitly.

  All actionable candidates for a setting share one conflict-resolution path,
  including compatibility supplements. Preserve the current policy: known conflicts
  withhold a final choice regardless of evidence rank; relevant unresolved reviewed
  constraints can withhold that setting's advice; drafts and known-inapplicable
  rules do not veto valid advice. Normalize targets so aliases do not evade this
  policy. The richer advice module must not publish an action contradicted by the
  original settings engine.
  DATA_3GXO74wp_END
  ~~~~

## Design for approval — Evaluation, weighting and presentation stages
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  ~~~~text
  DATA_bNCdRF5u_START
  1. **Coverage and collection:** discover the applicable definition sets and
     supported configuration sources for this setup. Include unset options with
     documented defaults and relevant system/component state. Track gaps in source,
     collection, interpretation and evaluation separately.
  2. **Assessment:** evaluate every supported relevant setting and applicable
     interaction before presentation filtering. Include known-good/no-change,
     overridden and known-inapplicable results. An interaction can change a finding's
     impact even when either setting alone appears harmless.
  3. **Weighting:** retain applicability, documented impact/significance, evidence
     strength, interaction/conflict severity, user-goal tradeoffs and cost of the
     proposed change as separate dimensions. Use them to produce a deterministic,
     explainable priority. Distinguish corrective recommendations, conditional
     tuning trials and informational cleanup. Do not manufacture percentage gains
     or treat uncertain impact as zero.
  4. **Presentation:** select the most useful findings for the default summary.
     Filtering, grouping and a display limit operate on the completed assessments,
     never on the set of checks to run. Detailed output and snapshots retain the
     normalized assessments, priority rationale and reasons for summary suppression,
     subject to existing redaction requirements.

  The implementation plan must specify and test the priority policy. It must
  consider all impact dimensions rather than optimize only FPS or latency. Known
  blocking compatibility/stability problems receive appropriate prominence;
  goal-dependent tradeoffs remain explicit when no user preference is known.
  Priority never overrides the conflict/source/applicability gates above.

  Coverage distinguishes at least: discovered, collected or default-resolved,
  evaluated, known-inapplicable, missing evidence, unsupported assessment and
  resource-limited. "Hidden from the summary" is a presentation property of an
  evaluated result, not a coverage state. Unsupported/high-potential-impact areas
  remain visible in the coverage ledger and drive further knowledge/collector work.
  Finite resource limits must record unfinished work rather than claiming that
  the affected settings were checked.
  DATA_bNCdRF5u_END
  ~~~~

## Design for approval — Game-specific research and adaptations
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  ~~~~text
  DATA_OBnVMPyc_START
  Reusable checks are the default. Version-scoped exceptions and experience records
  are declarative supplements matched to the captured configuration. They must
  show what matches, differs or remains unestablished. A game title match alone
  cannot establish applicability.

  Use maintained upstream adaptation information where a recognized format can be
  read statically. UMU identity lookups and protonfixes can supply identity and fix
  context; do not execute fetched Python or claim to interpret arbitrary scripts.
  Raw issue reports and ProtonDB pages can be linked as research context. They do
  not become automatic recommendations through keyword extraction. Structured,
  reviewed experience records may support conditional trials.

  No external community API is a required dependency for core assessment. A
  verified provider can be added later through the same provenance model.
  DATA_OBnVMPyc_END
  ~~~~

## Design for approval — Declared networking and cache behavior
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  ~~~~text
  DATA_Ynj5xvL3_START
  **Proposed technical choices for approval:**

  - `analyze` may retrieve missing version-matched knowledge automatically. Before
    requests, declare the provider domains, purpose and public identifiers being
    requested. Text mode uses a readable notice; JSON mode keeps stdout machine-
    readable and reports network activity in structured metadata. Notices do not
    become an interactive approval prompt for each request.
  - Requests use public repository/release/component identifiers and, when needed
    for an enabled game-context provider, public game/store IDs. They do not upload
    private paths, account IDs, raw launch commands, logs or complete reports.
  - `--offline` forbids network requests and uses cached/embedded knowledge. Failure
    to fetch knowledge affects the dependent decisions; it does not discard already
    collected facts or unrelated advice. This preserves useful disconnected use.
  - Immutable revision-addressed documents are reused by content hash. Mutable
    release indexes are refreshed on an explicit refresh or after a proposed
    24-hour cache interval. Timestamp/freshness is reported independently of source
    applicability; a newer release does not make the installed release obsolete.
  - A refresh builds and validates a complete candidate bundle before atomically
    publishing it. Failed/incomplete refreshes retain the prior usable bundle.
  - Embedded reviewed definitions are the bootstrap. Prefer a compatible reviewed
    cached pack explicitly superseding that bootstrap; fetched raw observations
    supplement it and never override reviewed semantics by recency alone. Ambiguous
    pack lineage is rejected. Record the chosen bundle hash and provider revisions.

  Knowledge retrieval has its own bounded HTTP interface, separate from read-only
  host collection and pure evaluation. The network client does not gain access to
  launcher/game paths. Fetching public knowledge needs no game-file reads and can
  be refreshed independently of a running game. It must not extend the duration of
  the guarded file scan: assemble a redacted capture first, then retrieve knowledge
  and evaluate that capture. A blocked/interrupted capture never publishes actions.

  **Storage choice:** reconstructible response bodies and indexes go under the
  tool's XDG cache directory; reviewed selected bundles referenced by snapshots go
  under its XDG data directory. These are immutable data objects, not binaries to
  load. A cache cleanup cannot change an existing snapshot's recorded report.
  DATA_Ynj5xvL3_END
  ~~~~

## Design for approval — History and report contracts
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: schema
- content:
  ~~~~text
  DATA_HIboeJ7K_START
  Every report identifies the captured fact set, selected knowledge bundle,
  definition/check versions, source revisions, review state and collection status.
  Network freshness and cache decisions are report metadata, not inputs silently
  read by the pure evaluator. The same captured facts and bundle yield the same
  decisions.

  `snapshot show` always renders the original recorded result. `snapshot reassess`
  uses a selected locally available current bundle and remains network-free; refresh
  knowledge separately when desired. This keeps reassessment meaningful while the
  game is running and prevents an implicit web lookup from changing a historical
  read operation. New captures embed enough normalized evidence and knowledge IDs
  to explain their results without live access to the original URLs.

  Earlier snapshot bytes and IDs remain unchanged. Add optional fields where that
  is genuinely backward-compatible; use a new envelope schema for incompatible
  action/definition changes rather than repurposing legacy meanings. Current draft
  previews remain draft during migration and are not blanket-approved by acceptance
  of this architecture.
  DATA_HIboeJ7K_END
  ~~~~

## Design for approval — Whole-setup coverage and delivery acceptance
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: nfr
- content:
  ~~~~text
  DATA_PNkTcqd2_START
  The implementation plan must start from a whole-setup coverage matrix and expose
  its gaps. It must include the full supported Proton/VKD3D surfaces and related
  DXVK/NVAPI, game, launcher/tool, driver, system and display settings. A few named
  examples or the settings selected for default display cannot become a scope
  boundary. Implementation order may prioritize impactful gaps, but the coverage
  ledger must retain the broader requirement.

  The coverage matrix spans, where implemented by the particular release:

  - Renderer, graphics API, device and feature-level selection.
  - Game graphics/quality, resolution, upscaling and feature combinations.
  - Launcher/profile inheritance, wrapper/tool participation and overrides.
  - Synchronization and scheduling controls.
  - Memory, allocation, upload-heap and queue behavior.
  - Shader/pipeline caching and compilation controls.
  - Presentation, frame limits, VSync and latency controls.
  - Compatibility overrides, DLL/component selection, NVAPI and feature toggles.
  - Wayland/HDR and other supported display integration settings.
  - Relevant driver, hardware-capability, CPU/power-policy and session/display
    configuration affecting the selected game.
  - Logging, diagnostics and path controls, labelled by purpose rather than
    indiscriminately recommended as performance tweaks.

  Delivery is accepted when:

  1. Version-matched inventory accounts for the documented settings, recognized
     source controls, aliases and composite-option tokens. The report exposes
     extraction/semantic gaps; there is no hidden shortlist of supported tips.
  2. Each setting can show its meaning, domain, conditional default, configured
     value/origin, availability, relevant prerequisites and assessment—or exactly
     which of those facts is not established. Unset relevant settings are included.
  3. Reusable checks apply to that inventory and the captured setup, including
     defaults/overrides, obsolete controls, invalid values, prerequisites and
     interactions. A different game with equivalent relevant facts receives the
     same general assessment without adding a game-specific evaluator.
     Changing summary filters or its item limit must leave the assessed setting
     and interaction set unchanged.
  4. Real reports provide useful, sourced decisions across multiple setting
     categories. Low-latency checks and configuration cleanup alone do not satisfy
     broad coverage; neither does an inventory whose entries all end in unknown.
     Individual unsupported conclusions remain withheld rather than invented.
  5. The normal CLI is exercised on the available real installations, including
     CS2 and Space Marine 2 as validation cases, and synthetic independent game
     identities/runner versions demonstrate reuse and version boundaries. Those
     game names do not define the assessment engine's scope.
  6. Assessments carry explainable impact/priority dimensions and cover interactions
     across layers. Tests verify that material compatibility/stability findings,
     sourced tuning opportunities and low-impact informational findings are
     prioritized appropriately without weakening evidence or conflict handling.
  7. The detailed assessment retains evaluated results omitted from the summary.
     Coverage distinguishes hidden findings from missing, unsupported or unfinished
     checks; a concise report cannot mask an unassessed part of the setup.

  A recommendation is not required for every diagnostic/internal/path variable.
  An explained default, justified no-change decision or inapplicability result can
  be useful. Where an actionable conclusion is unsupported, identify the missing
  basis for that setting. Publication of source claims still requires review;
  the suspended frame-generation inference is not reinstated.

  Acceptance checks also cover version mismatch, changed upstream format, unknown
  custom builds, alias/override precedence, conflicting advice, interrupted capture,
  network failure/offline mode, atomic refresh and old-snapshot preservation. A
  specific reported FPS/latency benefit is never an acceptance claim without the
  corresponding measurement evidence.

  Implementation can proceed in batches across this coverage matrix, but progress
  must report category and setting coverage, including discovered, interpreted and
  evaluated entries, actionable findings and evaluation gaps. A successful
  single-category demonstration is not completion of the application goal.
  DATA_PNkTcqd2_END
  ~~~~

## Design for approval — Implementation-plan choices remain unapproved
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: nfr
- content:
  ~~~~text
  DATA_OUSY186N_START
  The builder may choose the HTTP crate, module layout, cache serialization,
  timeouts/body limits, small expression representation and fixture organization
  consistent with this design and existing Rust/MSRV/style constraints. The plan
  must specify source endpoints and release bindings, initial definition/check
  coverage, migration steps and the real-report acceptance procedure.

  The following are proposed choices to confirm with this design: automatic
  declared retrieval in `analyze`, explicit offline mode, the 24-hour index cache,
  static definition-pack distribution, claim-level maintainer review, one shared
  decision resolver, selected-game-only local runner-content reads and network-free
  snapshot reassessment. They are not recorded as prior user decisions.

  Builder review identified real-versus-synthetic acceptance and the guard for
  all-installed inventory as material planning questions. The subsequent user
  corrections established that acceptance must cover the whole impactful setup,
  evaluate and weight its settings/interactions, and apply presentation filtering
  only afterwards. Sections 1, 6 and 10 now make that governing requirement explicit.
  Section 5's selected-game guard boundary remains a proposed implementation choice
  preserving the existing collection policy.
  DATA_OUSY186N_END
  ~~~~

## Implemented advice preview — Draft actions and publication gate
- source: docs/advice.md
- type: api-contract
- content:
  ~~~~text
  DATA_Tkw285Nw_START
  This document describes the implemented preview at `b419a13`. The user subsequently
  selected a general, deterministic, LLM-free approach with declared network
  lookups; see the [design for approval](superpowers/specs/2026-11-01-deterministic-advisor-design.md).
  The candidates below remain unapproved during that redesign.

  ## Product acceptance

  The next product milestone is useful, defensible answers for the automatically
  selected CS2 and Space Marine 2 setups. Collection and passing software tests
  support this milestone; neither proves game compatibility or a tuning benefit.

  Recommendations may use documented behavior or comparable experience. A reported
  workaround can justify a conditional trial with visible differences and an undo
  step. It cannot justify a measured gain or a universal compatibility assertion.
  Only the facts relevant to a decision gate that decision: unresolved wrapper
  execution does not erase a known saved game setting, but it does limit claims
  about the effective environment.

  ## First preview

  The user requested review of exact report wording before publication. Advice
  catalog `data/knowledge/advice.toml` therefore contains four **draft** candidates:

  The [real-setup review](advice-review.md) quotes the three proposals that matched
  the local installations and documents their conditions, sources and rollback.

  | Candidate | Collected basis | Proposed decision | Evidence limit |
  | --- | --- | --- | --- |
  | CS2 in-game low latency | Steam app identity, native platform, supported saved mode, saved NVIDIA device matching an installed PCI device | Enabled as baseline; Boost is a deliberate power/FPS/latency tradeoff | NVIDIA's guide is Windows-oriented; Linux menu availability and driver behavior require confirmation |
  | Native CS2 Proton declarations | Native platform and specific launcher/script declarations | Clean up per-game Proton-only settings when wrappers do not need them | Script exports remain declarations; shared scripts and native HDR/layers need separate handling |
  | Legacy NVAPI toggle | Collected legacy toggle and exact pinned CachyOS entry script | Stop relying on `PROTON_ENABLE_NVAPI`; remove it if it serves only Proton | Wrappers may consume it; this is not proof NVAPI is active and is not a reason to force NVAPI |
  | Space Marine 2 upload heaps | Steam identity, Windows platform, exact runner script, collected `VKD3D_CONFIG` tokens | Symptom-dependent `no_upload_hvv` A/B trial, preserving other tokens | Older reports conflict by scene and hardware; no bottleneck or symptom is measured locally |

  The withdrawn saved-frame-generation exclusion remains suspended. None of these
  candidates asserts a tested Space Marine 2 low-latency/FG conflict or missing game
  integration.

  ### Usage

  From the repository root after building, use the exact game key returned by
  `discover`; it is a record identifier, not a path or plain Steam App ID:

  ```sh
  ./target/debug/gsadvisor discover
  ./target/debug/gsadvisor analyze GAME --preview-advice
  ./target/debug/gsadvisor analyze GAME --preview-advice --json
  ```

  `--preview-advice` exposes unapproved proposals for review. It performs the normal
  guarded collection and no setting changes. Ordinary assessment lists pending
  candidates without exposing proposed actions. Drafts never populate `action`;
  preview proposals live in `proposed_action`, with `status=draft` and no review.
  Blocked, aborted or failed collection suppresses both actions and proposals.

  Publication requires an explicit per-rule review record covering every referenced
  source revision. Source changes invalidate that record. No CLI flag approves a
  rule. The first reviewed set will appear in ordinary `analyze` without requiring
  manual facts or a preview flag.
  DATA_Tkw285Nw_END
  ~~~~

## Implemented advice preview — Knowledge and case matching
- source: docs/advice.md
- type: protocol
- content:
  ~~~~text
  DATA_FIEIQdz9_START
  Six references record source scope and retrieval date. Official source-code
  semantics, vendor guidance, mirrored convar labels and individual reports retain
  different evidence strengths. A finding uses its weakest referenced source;
  source strength is not a confidence percentage or a measurement.

  Three Space Marine 2 cases retain both improvement and regression outcomes. The
  report compares public game identity, game version/build, runner, GPU, driver and
  reported bottleneck. It does not invent a Steam-build-to-patch mapping, active GPU
  or performance symptom. A matching game alone cannot turn an old case into a
  current validated fix. Data contains original factual summaries and references,
  not copied reports, attachments or private user details.
  Driver comparisons use installed devices of the reported vendor; a known driver
  from another GPU vendor cannot fill a missing value. Installed driver matches
  still do not establish which device/driver was used at runtime.

  The current implementation is offline. Research is performed during catalog authoring;
  assessment and reassessment use embedded versioned knowledge with a content hash.
  DATA_FIEIQdz9_END
  ~~~~

## Implemented advice preview — Collection and history schema
- source: docs/advice.md
- type: schema
- content:
  ~~~~text
  DATA_C4uwwVFP_START
  `advice_context` records public Steam app identity and a closed allowlist of
  numeric tuning declarations. `VKD3D_CONFIG` accepts only `descriptor_heap` and
  `no_upload_hvv` tokens in this slice; other values become unknown rather than
  exporting raw strings. Launcher order, source and configured provenance are
  retained. Goverlay `fgmod` exports remain separate script declarations.

  Both `advice_context` and `advice` are optional additions to automatic v2. Their
  absence preserves older snapshots' serialized bytes and IDs. Reassessment runs
  current advice against captured context only; old captures without public app
  identity do not gain a guessed identity from their title or key. Preview proposals
  are not carried into a normal reassessment. Comparisons classify context changes
  as configuration, catalog updates as knowledge and findings as assessments.
  DATA_C4uwwVFP_END
  ~~~~

## Implemented preview's stated next coverage
- source: docs/advice.md
- type: nfr
- content:
  ~~~~text
  DATA_rzZfzFBe_START
  ## Next coverage, driven by decisions

  After review of this first report, the next decisions to implement are:

  1. Game-specific low-latency integration evidence and version-scoped recommended
     paths for standard VKD3D, the alternate fork and native CS2.
  2. Frame-generation variant and selected game settings, rather than an enabled
     Boolean alone, where needed for a decision.
  3. VSync, game/MangoHud/Gamescope frame caps and the user's responsiveness versus
     presentation goals; multiple limiters are not automatically a conflict.
  4. NVAPI/Reflex overrides, replacement DLLs, HDR/Wayland and wrapper settings, each
     with an applicable documented decision or a specifically identified blocker.

  This preview does not claim complete Proton-variable coverage. The expanded
  declaration allowlist supplies inputs for upcoming rules, not automatic approval
  of every collected setting.
  DATA_rzZfzFBe_END
  ~~~~

## CS2 automatic collection — Launch-chain declarations
- source: docs/cs2.md
- type: protocol
- content:
  ~~~~text
  DATA_CmsIZOqH_START
  The ordinary `discover` → `analyze GAME` workflow reads Steam's saved launch
  options and CS2 video settings. No manual launch string or saved profile is needed.

  ## Launch-chain declarations

  The literal chain grammar recognizes:

  ```text
  <selected Goverlay fgmod> dlss-swapper game-performance %command%
  ```

  The private script path stays internal. Reports identify the three wrappers in
  order as `goverlay_fgmod`, `dlss_swapper`, `game_performance`. Bare helper names and
  their `/usr/bin/` forms are recognized, with no guessed PATH resolution. Arguments
  after `%command%` remain literal game arguments. Without `%command%`, all options
  remain appended game arguments, including text that resembles wrapper names.

  `launch_chain.status = supported` describes **syntax**, not verified execution.
  The referenced CachyOS `dlss-swapper` exports Proton NGX / DXVK-NVAPI DLSS
  overrides. Its `game-performance` requests a performance power profile during
  execution. The names in launch options establish neither installed script identity
  nor successful runtime effects. The application never invokes either helper.
  DATA_CmsIZOqH_END
  ~~~~

## CS2 automatic collection — Legacy generated fgmod exports
- source: docs/cs2.md
- type: protocol
- content:
  ~~~~text
  DATA_rjMKYJYa_START
  The selected script is read under the continuous selected-game process guard,
  through the same bounded, no-follow, read-only boundary as other configuration.
  The accepted declaration layout has a Bash shebang, a `1.7.2` or `1.7.3` label and
  unique generated export-block markers. These are format labels, not exact upstream
  source identity. The block is limited to 128 lines; the file to 2 MiB / 4,096 lines.

  Allowlisted literal numeric exports appear under
  `configured_tools["goverlay.fgmod.export.<KEY>"]`, with a script-hash observation
  named `goverlay.fgmod.script`. Unknown names, credentials and private path values
  are discarded. Multiple assignments on one export line are supported. Conflicting
  literal declarations remain ambiguous. Dynamic export lines are omitted with a
  specific coverage gap while independent literal lines remain available. Inherited
  Wine DLL override expressions and preload paths are never expanded or exposed.

  These declarations do not enter the effective environment used by recommendation
  rules. `wrapper_effects_unverified` withholds advice that would otherwise assume
  the launch environment was reconstructed. No script is sourced, executed or changed.
  DATA_rjMKYJYa_END
  ~~~~

## CS2 automatic collection — Saved video configuration
- source: docs/cs2.md
- type: schema
- content:
  ~~~~text
  DATA_p14W2ML6_START
  For Steam app `730`, native or Flatpak, the collector reads
  `userdata/<account>/730/local/cfg/cs2_video.txt` only when exactly one numeric
  account directory exists. Membership is rechecked after reading. Account IDs and
  paths never appear in reports. Multiple/changing accounts and symlinks withhold
  the saved declarations.

  The supported shape is a single `video.cfg` object with `Version = 16`. Duplicate
  keys, future versions and out-of-range values are rejected. The narrow allowlist
  covers resolution, saved device IDs, fullscreen, VSync, low-latency mode and refresh
  numerator/denominator. Zero refresh fields are retained as raw values, not converted
  into a guessed refresh rate. A saved device ID does not select a runtime GPU.

  Facts are stored as `game_declarations["cs2.saved.<key>"]`. Text reports summarize
  resolution, VSync and the saved low-latency mode. The pinned game convar description
  maps `r_low_latency`: `0` off, `1` on, `2` NVIDIA-only on + Boost. This labels saved
  configuration; it does not establish runtime support or an optimal mode.
  DATA_p14W2ML6_END
  ~~~~

## Implemented history slice — Workflow and exit contract
- source: docs/history.md
- type: api-contract
- content:
  ~~~~text
  DATA_SERLTcw9_START
  Phase 4's history slice adds immutable automatic-assessment snapshots, comparison,
  user experience marks and offline reassessment. Recommendation approval, automatic
  adaptation identification and multi-rule conflict ranking remain separate Phase 4
  work. Production rules still require human source/applicability review.

  ## Workflow

  Run the examples from the repository root after building. `GAME` is an exact key
  from `discover`. `BEFORE`, `AFTER` and `SNAPSHOT` stand for the full 64-character
  IDs printed by `snapshot save` or `snapshot list`; they are not paths. Stop the
  selected game before saving a new assessment.

  ```sh
  ./target/debug/gsadvisor snapshot save GAME
  ./target/debug/gsadvisor snapshot list GAME
  ./target/debug/gsadvisor snapshot show SNAPSHOT
  ./target/debug/gsadvisor snapshot compare BEFORE AFTER
  ./target/debug/gsadvisor snapshot mark SNAPSHOT worked-well
  ./target/debug/gsadvisor snapshot reassess SNAPSHOT
  ```

  Every command accepts `--json`. Omit `GAME` from `snapshot list` to see all saved
  assessments, oldest first. `snapshot mark SNAPSHOT unmarked` clears the experience
  mark. No command deletes snapshots. `analyze` remains an unsaved assessment;
  `snapshot save` performs the same guarded collection and then explicitly saves it.

  `save` retains the analysis exit status: 0 completed, 3 partial, 4 blocked, 5 aborted,
  1 failed. A blocked or aborted report can be saved with its original status and
  coverage; it is never promoted to a complete capture. Errors that prevent an
  assessment from being constructed do not create a snapshot. Historical show/list/
  compare/mark operations return 0 on success, even when the saved report was partial.
  Reassessment returns 3 because it is limited to captured evidence. Usage/storage
  errors return 2 with static, path-free diagnostics.
  DATA_SERLTcw9_END
  ~~~~

## Implemented history slice — Stored data, identity and schema
- source: docs/history.md
- type: schema
- content:
  ~~~~text
  DATA_YE2QSTva_START
  - Snapshots live in `$XDG_DATA_HOME/gamesetupadvisor/snapshots/`, defaulting to
    `~/.local/share/gamesetupadvisor/snapshots/`.
  - Separate mutable marks live in `$XDG_STATE_HOME/gamesetupadvisor/snapshot-marks/`,
    defaulting to `~/.local/state/gamesetupadvisor/snapshot-marks/`.
  - A snapshot contains the redacted automatic v2 report, including its guard
    outcome/transitions, original rule/source versions, and capture start/finish
    timestamps in Unix milliseconds. The capture interval surrounds discovery,
    guarded analysis and publication preparation; individual facts have no invented
    per-read wall-clock timestamps.
  - The comparison key is the discovered game key, profile `automatic`, and a random
    local-instance token stored as `local-instance.json` in the snapshot directory.
    Manual fallback keys already distinguish their saved registration profiles.
    The token uses OS randomness, never hostnames, account names or hardware IDs.
    It identifies this XDG data installation, not verified physical hardware;
    copying that data retains the token. Relocated games may have different keys.
  - Different comparison keys are refused. No heuristic merges same-title games,
    different installations or machines. There is no cross-instance override yet.
  - The ID is SHA-256 over the canonical capture object. Object keys are sorted;
    the outer snapshot is also stored in canonical JSON. Timestamps distinguish
    capture occasions. Identical payloads are idempotent, not overwritten.

  The public schemas are `snapshot-v1.json`, `comparison-v1.json` and
  `reassessment-v1.json`. `schema --snapshot`, `--comparison` and `--reassessment`
  emit them. Snapshot v1 contains automatic v2; older/unknown formats are rejected
  with a clear supported-version message. This slice accepts captures generated by
  the tool; importing arbitrary external reports is not implemented. The checksum
  detects corruption; it is not an authenticity signature.

  The native-Linux follow-up adds optional `execution` metadata to automatic v2 and
  reassessment v1. Earlier captures omit it and retain their canonical content IDs;
  no platform is inferred for them retrospectively. New native captures retain their
  declaration-based assessment scope during offline reassessment. See
  [native platform and runtime coverage](native-linux.md).

  Optional per-setting `resolution` metadata records current same-setting evidence
  ranking and conflict handling. Older captures omit it and retain their content IDs.
  Offline reassessment derives it from captured facts; comparison classifies it as
  an assessment change. See [rule resolution](rule-resolution.md).
  DATA_YE2QSTva_END
  ~~~~

## Implemented history slice — Meaningful comparison
- source: docs/history.md
- type: protocol
- content:
  ~~~~text
  DATA_WQPLDOhO_START
  Comparison groups differences in configuration/provenance, component inventory,
  system declarations, collection coverage, catalog/tool versions, and assessments.
  Both capture statuses are always shown. A difference in recorded setup fields is
  not proof that the actual setup changed: a formerly unavailable source can supply
  new information. Coverage and knowledge indicators provide that context rather
  than assigning an unproven cause to a changed assessment.

  Configuration comparisons include source-labelled environment values, runner
  selection, collected tool/game/NVAPI declarations, feature facts and game build.
  Omitted, unknown and explicitly disabled values remain distinct. Assessment entries
  retain their rule IDs, versions, sources and review status, so additions, removals
  and changes can be inspected.

  Binary scan slots are not persistent identities. Comparisons use multisets of
  successful included file hashes grouped by area and candidate role, with numeric
  version/architecture/size and copy counts. Reordered slots, inode replacements
  with identical bytes and file timestamps do not create false component changes.
  An updated file appears as inventory removal/addition; the tool does not claim
  that two anonymous files occupy the same path. Missing inventory can reflect
  truncation, cancellation or other collection gaps. Failed attempts are compared as
  coverage counts. Neither inventory nor a known NVAPI release establishes runtime use.

  Capture times, guard timings/transition timestamps and raw source-file hashes are
  retained for provenance but omitted from semantic comparison. Unknown configuration
  bytes changing outside the collected allowlist are not interpreted as setting
  changes. Source participation and errors remain comparable coverage.
  DATA_WQPLDOhO_END
  ~~~~

## Implemented history slice — User marks and reassessment
- source: docs/history.md
- type: protocol
- content:
  ~~~~text
  DATA_FzKTO1ex_START
  `worked-well` records the user's experience separately, with an explicit
  `user_experience` basis. It never changes snapshot bytes, rule review status or
  recommendations. Updates are atomic, with the last completed mark write winning.
  Free-form notes are not included in this first slice.

  `reassess` runs the current settings rules and NVAPI catalog over the original
  captured facts/file hashes only. It returns a new derived report referencing the
  snapshot ID and captured status, with current catalog hashes and source versions.
  It does not rediscover the game, read its configuration/binaries, check processes,
  update the snapshot or claim that the stored facts describe today's setup.
  Catalog 0.2.1 suspends the [earlier saved-frame-generation recommendation](space-marine-2.md).
  Reassessment withholds that advice even when the old capture contains exact
  artifact matches and saved frame generation. Showing a historical snapshot still
  displays its original recorded result; reassessment never rewrites it.
  All history-only commands work while a game is running.
  DATA_FzKTO1ex_END
  ~~~~

## Implemented history slice — Storage boundary and limits
- source: docs/history.md
- type: nfr
- content:
  ~~~~text
  DATA_vo0MA71G_START
  Only explicit save/mark commands create application-owned data/state directories.
  They use private 0700 directories and 0600 files, descriptor-relative access,
  no-follow opens, and owner/regular-file/single-link checks. The user-selected XDG
  base can be an alias; application descendants cannot be symlinks. Immutable files
  are written to a unique temporary file, synced, and published with atomic
  no-replace rename. Existing snapshots and the local-instance token are never
  truncated. Marks use separate atomic replacement. Directory updates are synced;
  interrupted temporary files are not interpreted as snapshots or deleted in bulk.

  Reads are bounded at 4 MiB/snapshot and metadata is rechecked around reading.
  Listings admit 1,024 snapshots, 4,096 directory entries and 64 MiB total snapshot
  bytes. Marks are bounded at 1 KiB and the instance-token record at 256 bytes.
  Checksums, canonical encoding, schema and comparison identity are verified on
  every load. Limits, corruption and inaccessible files produce explicit errors.
  Read-only history commands do not create missing directories or invoke collection
  workers. Saving uses the existing guarded workers. No network request, inspected
  executable, launcher script or privilege elevation is used.
  DATA_vo0MA71G_END
  ~~~~

## Native Linux — Execution declaration schema
- source: docs/native-linux.md
- type: schema
- content:
  ~~~~text
  DATA_H8GMHfa2_START
  Steam's configured launch selection can describe a native Linux game, a Windows
  game using a compatibility tool, or an unresolved choice. Steam Linux Runtime is
  a Linux library/container environment used both directly by native games and as
  a declared dependency of Proton. Its presence does not by itself identify the
  game's selected platform, the effective executable, or actual runtime use.

  The automatic report's optional `execution` object records:

  - `platform`: `native_linux`, `windows` or `unknown`, based on launcher metadata.
  - `compatibility`: no compatibility tool, Steam Linux Runtime, other declared
    Linux compatibility, Windows compatibility, or unknown.
  - `source`: the selected Steam configuration/mapping source, when established.
  - `steam_runtime`: an identified runtime, its selection/dependency source and
    whether its installation root was found. This is not a runtime health check.

  The collector preserves existing per-game/Deck/app-default/global precedence.
  It does not infer a native selection merely because a game's platform list
  includes Linux when a higher-priority compatibility choice exists.
  DATA_H8GMHfa2_END
  ~~~~

## Native Linux — Supported metadata and guarded reads
- source: docs/native-linux.md
- type: protocol
- content:
  ~~~~text
  DATA_hlVDlZfM_START
  - Case-insensitive built-in tool and alias lookup matches the normalized appinfo
    keys. This resolves entries such as `SteamLinuxRuntime_sniper`; ambiguous alias
    matches are refused rather than selecting an arbitrary installation.
  - Known built-in runtime app IDs identify Scout (1070560), Soldier (1391110),
    Sniper (1628350) and Steam Runtime 4 (4183110). They are recorded only when the
    selected mapping resolves to that ID, not from guessed directory names.
  - A matching custom `compatibilitytool.vdf` supplies `from_oslist`/`to_oslist`
    alongside the installation path from the same bounded read. Exact Windows →
    Linux and Linux → Linux declarations are supported. Missing/other declarations
    remain unknown; custom tools take precedence over built-in lookalike names.
  - A selected compatibility tool's `toolmanifest.vdf` may declare
    `require_tool_appid`. Known runtime dependencies are resolved through installed
    app manifests, independently of the game's platform. Missing runtime roots and
    malformed/unsupported dependency declarations produce coverage gaps.
  - A `PROTONPATH` override invalidates the prior platform/runtime classification;
    the replacement's platform is not guessed from its name. Runtime dependency
    metadata can still be read from the selected replacement.

  All these configuration reads use the selected-game continuous guard and existing
  bounded, read-only host interface. Installed runtime payloads, launch scripts and
  game binaries are never executed. Disabled integration policies remain in effect.
  Other launcher adapters currently retain unknown platform classification unless
  their independently supported facts establish it in a future extension.
  DATA_hlVDlZfM_END
  ~~~~

## Native Linux — Report and collection scope
- source: docs/native-linux.md
- type: protocol
- content:
  ~~~~text
  DATA_TtABLbAi_START
  For a launcher-declared native-Linux selection, the current Windows compatibility
  rules are not evaluated in the resulting report, and the generic DXVK-NVAPI
  release-feature list is omitted. This is a declaration-based assessment scope,
  not a statement that an arbitrary wrapper could never launch a Windows program.
  An unsupported chain remains visible and actual execution remains unknown.

  Native collection retains supported launcher, GOverlay/MangoHud, Linux/default
  game-configuration declarations and system evidence. It skips the PE candidate
  search, Wine prefix/runner component scans, Proton runner-version interpretation,
  DXVK configuration and Windows-specific Unreal config locations. Stray DLLs do
  not turn a native installation into a Windows assessment. No ELF or launch-script
  parser is implemented yet; `native_elf_and_script_inspection` explicitly records
  that gap. Native settings/recommendation coverage therefore remains partial.

  Unknown platform selections retain the existing conservative Windows-evidence
  collection and explicit unknowns. A known Windows compatibility selection retains
  the PE/NVAPI workflow, even if it declares the same Linux runtime as a native game.
  Full catalog references remain in JSON for knowledge provenance; native text
  shows the relevant collection references rather than the Windows advice catalog.

  Text shows a directly selected Steam runtime once, without repeating an identical
  runner-selection entry; a Windows runner and its runtime dependency remain separate.
  New native captures omit the PE-specific delayed-import coverage entry; the broader
  native ELF/script inspection and runtime-use gaps still apply. Optional Unreal
  configuration probes do not imply engine identity, so absent locations are quiet.
  Actual read/parse failures remain visible. The Unreal source is shown in text only
  when an observation or coverage gap references that format; JSON retains the full
  source catalog. Existing snapshots retain their original captured coverage.
  DATA_TtABLbAi_END
  ~~~~

## Native Linux — Steam launch-option grammar
- source: docs/native-linux.md
- type: protocol
- content:
  ~~~~text
  DATA_xVRujeyR_START
  Literal options without `%command%` are appended game arguments. Even strings
  such as `PROTON_USE_WINED3D=1` or `mangohud` are arguments in this form, not collected
  environment assignments or requested wrappers. Raw argument values are discarded.

  With `%command%`, the existing bounded wrapper/environment grammar applies.
  Quoted/embedded or duplicate command placeholders, dynamic expansion and shell
  operators are unsupported. An otherwise literal template with an unrecognized
  wrapper/argument form reports `launch.unsupported_wrapper_or_arguments` separately
  from `launch.literal_syntax`. No wrapper is executed to determine its behavior.
  DATA_xVRujeyR_END
  ~~~~

## Native Linux — History and schema compatibility
- source: docs/native-linux.md
- type: schema
- content:
  ~~~~text
  DATA_J7OwX3TD_START
  `execution` is an optional extension to automatic v2 and reassessment v1.
  Earlier automatic v2 snapshots without it remain readable: absent metadata is not
  invented, and serialization omits the field so their canonical bytes/content IDs
  remain stable. Existing snapshot v1 files need no rewrite or migration.

  Comparison includes the recorded execution declaration. Scoped NVAPI context is
  an assessment difference, so a Windows/native scope change is not misreported as
  a changed catalog. Offline reassessment honors captured platform declarations;
  old snapshots with no declaration keep their unknown scope. Reading, comparing
  and reassessing history performs no new platform discovery.
  DATA_J7OwX3TD_END
  ~~~~

## Implemented same-setting resolution — Policy v1
- source: docs/rule-resolution.md
- type: protocol
- content:
  ~~~~text
  DATA_6ZHkprt7_START
  ## Scope

  The remaining Phase 4 rule-engine slice combines evaluated rules for the **same
  setting**. It is used by saved-manual assessment, automatic assessment and offline
  snapshot reassessment. Native-Linux assessment still excludes the Windows catalog.
  Resolution is pure: it performs no collection, network access or setting changes.

  The built-in catalog contains four draft rules, including the suspended
  [saved-frame-generation candidate](space-marine-2.md).
  Conflict scenarios use explicitly hypothetical reviewed
  fixtures; they do not establish a real game compatibility claim. Cross-setting
  interactions remain the responsibility of the individual combination rules.

  ## Policy v1

  1. Preserve every rule's identity, version, assessment, reasons, source references
     and human-review record. Rules may share a setting but not a rule ID; catalogs
     are bounded to 64 rules. Each rule must reference the sources its implemented
     evaluator depends on, and its human review must cover those pinned revisions.
  2. Draft rules and reviewed rules known to be outside the setup's scope are
     `not_actionable`. They neither supply advice nor veto an applicable reviewed
     rule. Missing applicability is **not** the same as known inapplicability.
  3. Convert actionable candidates to concrete values: `keep_configured` uses the
     collected configured value, `keep_default` uses the scoped documented default,
     and `review_manual_disable` means Boolean false. Values must fit the rule's
     domain, availability must be established and the individual assessment must
     support a proposal. Unknown values, missing/stale review or source evidence,
     and unresolved reviewed rules withhold advice for the setting.
  4. Different known proposed values produce `conflict`, even if one rule has
     stronger evidence. A known disagreement remains a conflict when another rule
     is unresolved. With no known disagreement, any unresolved reviewed rule makes
     the setting `unresolved`. If all applicable reviewed rules agree on a known
     value, their proposals are `supported`.
  5. Evidence strength is the weakest referenced source, using the existing A–D
     source scale. Actionable candidates receive dense ranks within their setting:
     equally strong candidates tie, and stronger evidence sorts first. Rule ID
     breaks presentation ties deterministically. Unranked results follow ranked
     results. **Rank is not permission to select a winner.**

  For conflict or unresolved outcomes, each rule's final `recommendation` becomes
  `insufficient_basis`. Its original finding remains visible, and its candidate is
  explicitly labelled as withheld. Related rule IDs make the disagreement or missing
  basis traceable. Stored-fact reports with conflicts/unresolved results are partial;
  automatic collection retains its existing guard/status semantics.

  For example, these are hypothetical evaluated proposals, not production rules:

  | Candidates for one Boolean setting | Outcome |
  | --- | --- |
  | Keep configured `true` (A), manually disable (B) | Conflict; both candidates shown; neither is final advice |
  | Keep configured `false` (A), keep default `false` (A) | Supported; equal evidence rank |
  | Keep configured `true` (A), reviewed rule with unknown component (B) | Unresolved; advice withheld |
  | Keep configured `true` (B), unreviewed draft proposing disable (A) | Reviewed proposal supported; draft supplies no advice |

  This does not add a general-purpose rule language. Catalog entries still use the
  implemented setting evaluators; new source-dependent behavior needs implementation,
  fixtures and human applicability review.
  DATA_6ZHkprt7_END
  ~~~~

## Implemented same-setting resolution — Reports and immutable history
- source: docs/rule-resolution.md
- type: schema
- content:
  ~~~~text
  DATA_Ult7pPwz_START
  `SettingReport.resolution` is an optional extension shared by report v1, automatic
  v2, snapshot v1 and reassessment v1. It contains the resolution policy version,
  pre-resolution candidate, outcome, source strength, evidence rank and related rule
  IDs. `recommendation` remains the final advice field; consumers must not execute a
  candidate from resolution metadata.

  Earlier captures omit `resolution`; deserialization keeps it absent and
  serialization omits it again. They retain canonical bytes/content IDs and their
  original findings. `snapshot show` renders captured results without recomputing
  advice. `snapshot reassess` applies current resolution to captured facts only.
  Comparison treats changed resolution as an assessment change, not a setup change
  or an invented catalog update. Source catalog versions/hashes remain independent
  from the explicit resolution-policy version.

  Text output shows strength/rank alongside the resolution. Conflicting candidates
  are labelled as withheld, with both the policy explanation and related rule IDs.
  Full rule evidence and final advice remain available in JSON.
  DATA_Ult7pPwz_END
  ~~~~
