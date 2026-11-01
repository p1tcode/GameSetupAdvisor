# Deterministic, version-aware whole-setup advisor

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

## 4. Knowledge ownership and distribution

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

## 5. Installed versions and source resolution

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

## 6. Normalized information and evaluation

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

### Evaluation, weighting and presentation are separate stages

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

## 7. Game-specific research and existing adaptations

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

## 8. Declared networking and cache behavior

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

## 9. History and report contracts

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

## 10. Whole-setup coverage and delivery acceptance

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

## 11. Decisions left to the implementation plan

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
