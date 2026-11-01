# Deterministic, version-aware setup advisor

Date: 2026-11-01

Status: Design for approval. The direction is agreed; implementation details below
are proposed technical choices. The current binary still uses embedded knowledge
and makes no network requests.

## 1. Intent and agreed requirements

GameSetupAdvisor should answer setup questions from the configuration and
capabilities collected for a selected game. Useful advice is the product acceptance
criterion. Discovering files, listing unknowns and passing software tests support
that criterion but do not satisfy it.

The user confirmed:

- The core must work completely without an LLM. Optional AI belongs to a later,
  separately decided feature; this work adds no AI provider integration.
- Network access is acceptable when declared to the user. The earlier prohibition
  was incorrectly recorded as a user requirement and is superseded.
- Knowledge should cover the environment variables of installed Proton variants
  and versions, with an understanding of their applicability and recommendations.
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

The next implementation crosses collection identity, knowledge retrieval and
assessment. It should be delivered in decision-producing slices, beginning with
the normal `discover` → `analyze GAME` workflow.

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

Defaults and requirements are typed expressions over known facts; they are not
inferred by feeding documentation prose to a general interpreter. Implement a
small closed vocabulary: equality, set membership, version-scope membership,
presence, conjunction and explicit unknown results. Extend it when a sourced
decision requires another operation. Catalog data never contains executable code.

Game adapters project normalized facts such as configured low-latency mode,
frame-generation variant, VSync and frame caps while preserving raw supported
declarations and their provenance. They must not equate similarly named but
different technologies: native Reflex, DXVK-NVAPI translation, an alternate VKD3D
fork and an external Vulkan layer remain distinct capabilities.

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

## 10. First delivery and acceptance

Deliver one complete generic path before expanding collection or adding more
game-specific tips:

1. Resolve the selected installed runner to version-matched source context and
   display its relevant option inventory, supported meanings and coverage.
2. Apply general native-versus-Proton setting applicability and version-scoped
   legacy/obsolete-option checks without any game-ID gate. For example, the
   current exact CachyOS legacy-NVAPI finding becomes a component rule and the
   native cleanup finding works for any confirmed native game.
3. Add a sourced low-latency decision using normalized API/integration/component
   facts, with at least one actionable, reviewed result from an actual CS2 or
   Space Marine 2 capture. This requires any further research/collection needed
   to establish the decision's applicability. A justified keep-enabled/baseline
   decision qualifies; a synthetic-only positive case or configuration cleanup
   alone does not. Show the precise missing requirement for the corresponding
   unresolved setup. Do not revive the withdrawn Space Marine 2 inference.
4. Run the normal CLI against CS2 and Space Marine 2, plus synthetic independent
   game identities and different runner versions. Demonstrate both a real useful
   matched decision and reuse across games; an inventory-only result fails the
   milestone. Publication of source claims still needs the required review.

This acceptance condition makes the product goal explicit; it is not a promise
that current evidence already supports either game's low-latency advice. If the
required evidence cannot be established, report the decision as blocked and
bring that specific blocker back to the user. Do not relax the milestone or
substitute another test-count/cleanup milestone without agreement.

Acceptance checks also cover version mismatch, changed upstream format, unknown
custom builds, alias/override precedence, conflicting advice, interrupted capture,
network failure/offline mode, atomic refresh and old-snapshot preservation. A
specific reported FPS/latency benefit is never an acceptance claim without the
corresponding measurement evidence.

Next decisions after that vertical slice: remaining Proton/DXVK/VKD3D variables,
NVAPI/Reflex paths, frame-generation variants, limiters, DLL overrides, HDR/Wayland
and relevant game settings. Expand based on setup questions answered, with a
coverage ledger separating discovered options from actionable reviewed checks.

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

Builder review identified the real-versus-synthetic low-latency acceptance boundary
and the guard for all-installed inventory as material planning questions. Sections
5 and 10 now make both explicit. The former follows the user's repeated practical-
advice requirement; the latter is a proposed implementation boundary preserving
the existing guard policy.
