# GameSetupAdvisor – MVP plan

Date: 2026-11-01

**Governing product requirement:** assess as much of the selected game's impactful
setup as possible. Evaluate relevant settings and interactions across game,
launcher/tools, Proton/Wine, graphics components, driver/system and display
configuration; weight the findings and then choose what the user sees. A short
report must not limit which settings are checked. Track unsupported or unassessed
areas explicitly. Named examples and the current collectors are not scope limits.

Status (2026-11-01): Phases 0–3 and the Phase 4 history/conflict-resolution slices
are implemented within documented coverage. Delivery now prioritizes useful
setup decisions. Four new advice candidates produce three proposals on the local
CS2/Space Marine 2 setups; the user requested [exact report review](docs/advice-review.md)
before publication. The four original settings rules remain draft, including the
suspended Space Marine 2 frame-generation exclusion. A published, applicable
recommendation remains an unmet acceptance goal. Phase 3 retains limited
Lutris/Heroic reading and explicit coverage gaps. See [current coverage](docs/coverage.md),
[the decision log](docs/decisions.md), [history](docs/history.md),
[rule resolution](docs/rule-resolution.md) and [the applicability audit](docs/space-marine-2.md).

`[CHANGED]` Revised 2026-10-31 after a critical review (see "Improvements and changes"). `[CHANGED r2]` Revised again on 2026-10-31 to record Per's decisions (level-1 blocking, privileges, language, license and project name). `[CLARIFIED r2]` The project, formerly called "Linux Game Support" (working title and folder name), is now named GameSetupAdvisor (§13). Earlier inventory statements below describe the review-time state; `docs/coverage.md` records the latest verified state.

Latest direction (2026-11-01): the core is deterministic and LLM-free. General
checks derive advice from collected setup/component facts; game-specific research
is supplemental. Scope covers the whole impactful setup, including the full
Proton settings and VKD3D variable surfaces for supported installed versions.
Evaluation coverage is independent of presentation filtering. Findings are
weighted by applicability, impact, evidence, interactions and tradeoffs.
Network access is permitted when declared to the user. The
earlier no-network requirement was incorrectly attributed to the user. The
[version-aware advisor design](docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md)
is pending approval; the current binary remains offline and existing advice
candidates remain unapproved.

Earlier focus (2026-11-01): deliver useful sourced decisions from the automatic
workflow. The [first advice preview](docs/advice.md) adds four scoped candidates,
explicit manual actions/conditional trials, comparable cases and per-decision
missing facts. The user requested exact report review before publication; these
candidates are not approved recommendations. Broader collection work is driven
by the next setup question it will answer.

Earlier correction (2026-11-01): catalog 0.2.1 suspends the saved-frame-generation
recommendation after its game-specific applicability was challenged. The v2
candidate adds D3D12/game-integration prerequisites and has no active review.
Collection/evaluator tests are not game-compatibility tests. See [the audit](docs/space-marine-2.md).

Earlier follow-up (2026-11-01): [CS2 automatic collection](docs/cs2.md) recognizes
the legacy Goverlay `fgmod → dlss-swapper → game-performance` launch chain,
projects script export declarations and reads single-account saved video settings.
This closes a real normal-workflow collection gap; a reviewed CS2 recommendation
is still pending.

Earlier follow-up (2026-11-01): a [Space Marine 2 recommendation](docs/space-marine-2.md)
connected automatically collected saved frame generation with exact CachyOS
entry-script and alternate-component artifact matches. Its original approval and
acceptance claim have been superseded by the applicability audit above.

Earlier follow-up (2026-11-01): Steam native-Linux/runtime-aware reporting distinguishes
selected platform, compatibility tool and runtime dependency; fixes case-normalized
runtime lookup and literal argument-only launch options; preserves earlier snapshots.
Native ELF/script inspection remains an explicit gap. See [native coverage](docs/native-linux.md).

Phase 1 update (2026-10-31): the manual-input vertical core is implemented:
named game/profile registration, limited launch parsing, typed facts and unknowns,
version-scoped candidate rules, a built-in TOML catalog, redacted text/JSON reports,
JSON Schema, deterministic golden tests and private XDG registration storage.
At that Phase 1 milestone all production rules remained draft; the source-verified
recommendation deliverable was still gated on human review. This update superseded the help/version-only
status above. Exact implemented scope and contracts are in [docs/phase1.md](docs/phase1.md).

## Improvements and changes (revision 2026-10-31)

The review compared the plan with the actual contents of the repository and with the tools installed on the development machine (only package versions, file names and key names in one configuration file were read; no values were copied). No agreed constraint in §2 has been removed or weakened. Additions and changes are marked inline:

| Marker | Meaning |
| --- | --- |
| `[NEW]` | New item, new section or new requirement |
| `[CHANGED]` | Existing text was changed |
| `[PROPOSAL]` | Recommended solution or value that must be confirmed, calibrated or probed |
| `[OPEN]` | A decision is missing; also tracked in §13 |
| `[CLARIFIED]` | Existing intent made more precise without changing it |

Markers with the suffix `r2` (for example `[CHANGED r2]`) were added or changed in revision 2, which records Per's decisions. Markers without a suffix come from revision 1. In revision 2 the whole document was translated into English; headings, numbering and structure are unchanged, so existing section references stay valid.

Revision 2 – decisions recorded:

| # | Decision | Outcome | Sections |
| --- | --- | --- | --- |
| 1 | Analysis level 1 in the MVP | Level 1 (reading launcher, prefix and tool configuration) is blocked while the game runs, controlled by a single policy value. "Running" means the target game's process tree only. | §2, §8, §11, §13 |
| 2 | Privileges | The program never requires root or admin rights; all MVP functionality works unprivileged as the normal user. Any future elevated capability is opt-in, with a plain-language disclosure and graceful degradation. The `/proc` allowlist is applied (same-user processes only, defined behavior for unreadable processes). The process-identity inconsistency is fixed. A no-root acceptance criterion is added. | §2, §8, §11, §13, §14, §15 |
| 3 | Language | English only, everywhere (code, identifiers, comments, CLI output, reports, catalog text, README/docs, commit messages and this plan). No localization layer. JSON output stays language-neutral. | §2, §4, §10 (Phase 0), §13 |
| 4 | License, MSRV and name | MIT only (not dual-licensed). MSRV stays at stable 1.99.1 (no conflict found). `[CLARIFIED r2]` The project name is **GameSetupAdvisor**: crate, internal ID, XDG directories and full binary are `gamesetupadvisor`, and the short binary alias is `gsadvisor`; collisions were re-verified for the final forms (§13). "for Linux" is used only as a descriptive phrase, so no Linux Foundation sublicense is needed; wording and non-affiliation rules are in §14. | §4, §9, §10 (Phase 0), §13, §14, §15 |

Revision 1 – main findings:

| # | Finding | Action |
| --- | --- | --- |
| 1 | Phase 1 depends on decisions that §13 deferred (starting rule set, version model, report language, license/name). | New Phase 0 (§10), extended §13 |
| 2 | The repository is empty apart from the plan: no version control, Cargo project, formatting/lint or CI. On the development machine no default Rust toolchain is set (`cargo` fails without `+stable`; stable 1.99.1 is installed). | Phase 0, §4 |
| 3 | The plan pins Faugus 2.5.5, but 2.5.4 is installed. Heroic is installed without configuration, and Faugus has no game data, so real fixtures do not exist for these. Lutris 0.5.22, Heroic 2.22.4, GOverlay 1.9.4 and proton-cachyos-slr 11.0.20261015 match the plan's pins. Steam exists both natively and as a Flatpak. | §7, §11, §12 |
| 4 | Steam is the first adapter but has no verified format considerations in §7. | §7 |
| 5 | The process guard contract is undefined even though completion criterion 6 refers to it. It was unclear what is blocked (only PE inspection or also configuration reading), what "no reading of process memory" means for `/proc`, and which signals and time limits apply. | §2, §8, §11 |
| 6 | Reading configuration can unintentionally write or read inconsistently (SQLite files, files the launcher writes concurrently). | §7, §11 |
| 7 | Reports, snapshots and fixtures can leak secrets and personal data (the Faugus configuration has, among other things, a field for an API key). No redaction policy. | §14 |
| 8 | Component identity: the DLL actually used is often in the prefix, not in the runner. Proton, DXVK, VKD3D and driver versions cannot be compared as plain semver. "Frame generation" is not defined, and the system profile (GPU/driver) is missing from the data model. | §5, §6, §13 |
| 9 | License and terms for knowledge sources and for the project itself were not assessed. | §6, §14 |
| 10 | The test strategy was missing: synthetic PE fixtures (real game DLLs cannot be checked in), JSON schema and golden tests, CLI exit codes, fuzzing and a precise definition of "unchanged" for write boundaries. | §10, §11 |
| 11 | Documentation was placed first in Phase 5. | §10 |
| 12 | The MVP scope is large (four adapters, process guard, PE, snapshots) with no cut line, and sources are partly moving references. Links and line anchors in §12 were not re-verified in this review. | §10, §12, §15 |

## 1. Goal

The program shall provide a launcher-independent overview of which game, Proton, DXVK, VKD3D and related settings are available and applicable for a specific game. It shall compare this with the configured setup, find possible misconfigurations and give reasoned recommendations.

Assess all supported potentially impactful settings across the game's full setup,
including relevant launcher/tool, driver, system and display configuration. The
application shall evaluate them even when their results are omitted from the
default report. Scope is determined by relevance to the game, not by a shortlist
of visible tips. Explicit coverage gaps prevent unimplemented checks being
mistaken for a clean bill of health.

The chain that must work in the MVP:

**Find game → identify versions/components → map relevant settings and prerequisites → read the setup → evaluate settings and interactions → weight findings → present useful manual advice.**

The goal is to reduce trial and error. The Space Marine 2 incident motivates the product: an enabled VKD3D low-latency setting caused stuttering and poor performance with frame generation, and the user resolved the problem by disabling it. The exact historical variable and component version are unknown; the incident is therefore not a finished, verified causal rule. `[NEW]` The incident is used as a synthetic regression scenario (fixture) for combination rules, not as a rule in itself. If the problem can be reproduced, the game build, runner/component revision, relevant environment variables and log are recorded first; only then is a rule formulated.

The tool shall supplement GOverlay and existing launchers. The development machine is stated to use CachyOS, KDE Plasma and an NVIDIA RTX 5080. The core shall be able to handle other distributions, desktop environments and GPU vendors.

## 2. Agreed constraints

- Rust as the main language, also in the MVP.
- CLI with a readable report and a versioned JSON format first.
- Launcher-independent core and manual game registration.
- Automatic discovery of launcher installations and the user's choice of active integrations.
- Static inspection before the game starts.
- Block analysis when the game is running or required process insight is missing. `[CHANGED]` What is blocked is specified in §8 (analysis levels); missing insight is never interpreted as "not running". `[CHANGED r2]` Decided: analysis level 1 (reading launcher, prefix and tool configuration) is blocked in the MVP, together with level 2, controlled by a single policy value (§8). "Running" means the target game's process tree only; other processes (the launcher client, other games, unrelated programs) do not count.
- Monitor game start and abort the inspection if a start is detected.
- Read DLL/EXE as data: metadata, imports, exports and known library identities.
- No loading or execution of inspected libraries, hooking, injection or reading of process memory. `[CLARIFIED r2]` Process insight is limited to the `/proc` allowlist in §8; `/proc/<pid>/mem`, `ptrace` and `process_vm_readv` are never used.
- No automatic changes to game, prefix, launcher or tool settings.
- The program may store its own settings, reports, knowledge data and snapshots.
- Recommendations shall have rationale, source basis, prerequisites and visible uncertainty.
- Unknown information shall not be interpreted as missing support or a disabled feature.
- `[CORRECTED 2026-11-01]` Network access for knowledge lookup is permitted when declared to the user. No telemetry or undisclosed upload of private configuration. The previous blanket no-network requirement was not the user's intent. The current binary is still offline; networking behavior is specified in the proposed advisor design.
- `[CLARIFIED 2026-11-01]` The core is fully functional without an LLM. Any optional AI integration is a separate future feature. General recommendations use version-aware component knowledge and collected setup facts; game-specific collectors and researched exceptions supplement them.
- `[NEW]` Read-only in game, prefix and launcher areas: files are opened read-only, and helper files (for example SQLite journals) are not written there (§7).
- `[NEW]` Secrets and personal data are not copied into reports, snapshots or fixtures without explicit permission (§14).
- `[NEW r2]` Unprivileged operation: the program never requires root or administrator rights. All MVP functionality works as the normal user, without elevated privileges, capabilities or setuid helpers. A capability that would need elevated privileges is opt-in and may only be added under the disclosure and fallback rules in §8 and §14; declining must never break the core.
- `[NEW r2]` English only: all code, identifiers, comments, CLI output, reports, catalog text, README/docs, commit messages and this plan are written in English. English is the only supported language; there is no translation or localization layer. JSON output is language-neutral (stable IDs, enum values and typed parameters).

A GUI, automatic application of settings, rollback of game configuration, automated benchmark runs and delta debugging come after the MVP and require separate decisions. The GUI framework and any database are not chosen.

## 3. The report is the main product

The assessment shall include relevant options even when the user has not already
enabled them. The default report prioritizes useful findings; detailed results
retain the full normalized assessment and coverage. Summary filtering must never
reduce the set of settings or interactions evaluated.

| Field | Meaning |
| --- | --- |
| Setting | Name, description, valid values and affected component |
| Availability | Whether the runner/component implements the option in this version |
| Prerequisites | Requirements for game integration, API, hardware, driver and other features |
| Game basis | What we know about the installed game version, with evidence |
| Defaults and automatic choices | Documented default behavior and known game adaptations |
| Configured value | Value, origin, scope and any overrides |
| Assessment | Suitable, documented problem, possible conflict, not relevant or unclear |
| Recommendation | Keep default, recommended manual value or insufficient basis |
| Evidence | Sources, rule version, component versions and uncertainty |
| Impact and priority | Applicable impact dimensions, interactions, evidence, tradeoffs and explainable presentation priority |

Weighting must account for compatibility, stability, performance/frame pacing,
latency, visual quality, resource use and power where relevant. It must not turn
unknown effects into zero impact or invented performance estimates. Preserve
known-good/default and inapplicable assessments, and distinguish results hidden
from the summary from checks that could not be performed. Priority does not
override source/applicability review or conflict withholding.

`[NEW]` Each report also has a summary with the analysis status (completed, partial, blocked, aborted or failed), data coverage (what was read, and what was unavailable or unsupported), tool version, schema version, rule version, knowledge version, which adapters and format versions were used `[NEW r2]` and the active policy values (for example the level-1 policy). "Not relevant" must be justified (for example that the game does not use D3D12). When several rules give conflicting recommendations, both are shown with their evidence strength; the tool does not silently choose between them, and gives no recommendation where the basis is insufficient.

`[NEW r2]` `[PROPOSAL]` Distro-aware recommendation text: when a recommendation involves installing or updating a package (for example a missing Vulkan driver package or a tool such as GameMode), the text may add the package-manager command for the detected distribution family, taken from `ID` and `ID_LIKE` in `/etc/os-release` (for example pacman, apt, dnf, zypper or nix), as a hint for the user. The command is never executed. For an unknown family the recommendation stays generic. Package names are catalog data with a source (§6), not hard-coded in rules.

Three different matters shall be kept separate:

1. **Included functionality:** Libraries or documentation indicate that a feature exists.
2. **Configured functionality:** Files and launch settings indicate that the feature is selected.
3. **Observed use:** An existing log confirms use in an identified earlier run.

A DLL in the game directory does not by itself prove active use. The absence of a library, an import symbol or a log line does not generally prove missing support. Dynamic API lookups, alternative implementations and incomplete insight must be able to yield the result "unknown".

Graphics latency, frame timing and network latency are treated as different matters. Static inspection shall not be used to promise a specific FPS gain.

## 4. Technology and proposed code layout

| Part | Choice |
| --- | --- |
| Core, adapters and rule engine | Rust |
| CLI | `clap` |
| Data models and JSON | `serde`, `serde_json` |
| Own configuration | TOML |
| Build and tests | Cargo |
| PE analysis | Chosen after a technical probe of imports, exports and version resources |
| Storage in the MVP | Versioned report and configuration files |
| `[NEW]` `[CHANGED r2]` Toolchain and quality gate | `rust-toolchain.toml` pinned to stable 1.99.1 and `rust-version = "1.99.1"` in `Cargo.toml` as the minimum supported Rust version (MSRV); `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test` as a common gate locally and in CI. Stable 1.99.1 is installed on the development machine, but no default toolchain is set; the pin makes the project build without `+stable`. The MSRV is raised only when a dependency or language feature requires it. |
| `[NEW r2]` License | MIT only (not dual-licensed): `license = "MIT"` in `Cargo.toml` and a `LICENSE` file in the repository root. |
| `[NEW r2]` `[PROPOSAL]` Dependency licenses | A `cargo deny` license allow-list limited to permissive licenses compatible with MIT (for example MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0). Copyleft dependencies (GPL, LGPL, AGPL) are excluded; MPL-2.0 needs an explicit decision. |
| `[NEW]` `[PROPOSAL]` Test tools | `assert_cmd` (CLI), `insta` (golden files), `proptest` (parsers and version comparison), `cargo-fuzz` (PE). Chosen when the need arises. |
| `[NEW]` `[PROPOSAL]` System interfaces | `rustix` or `nix` for `/proc`, resource limits and process control; `unsafe` is confined to the guard/worker modules. |
| `[NEW]` Dependency hygiene | `cargo deny` and/or `cargo audit`; extra scrutiny of parsers that read untrusted files. |
| `[NEW]` Version model | Separate comparison per component family (Proton/GE/CachyOS, DXVK, VKD3D, Wine, driver, Mesa). An unknown version format gives "unclear", never guessing (§13). |
| `[NEW r2]` `[CLARIFIED r2]` Internal ID | `gamesetupadvisor`, the project name GameSetupAdvisor in lowercase (§13): used for the crate and binary name, the XDG directory names (§9) and the `tool` field and schema `$id` in JSON output. It must not change once data is written, so it is fixed before Phase 1. |

Proposed structure, which can start as a single Cargo project: `[CHANGED]` with `src/lib.rs` (core) and `src/main.rs` (CLI), so that the core does not depend on the CLI. The worker process (§8) is started as a hidden subcommand or a separate `[[bin]]` by re-executing the program's own binary; the choice is made in Phase 2. Split into a Cargo workspace only when the boundaries are stable.

```text
src/
  cli/           commands and presentation
  model/         games, launch profiles, observations and assessments
  catalog/       settings, version requirements and source references
  adapters/      launchers, game configuration and tool formats
  discovery/     installations, components and system information
  inspection/    static file analysis and worker process
  guard/         run status, process monitoring and abort
  rules/         deterministic assessment of collected facts
  reports/       text, JSON, snapshots and comparison
  privacy/       redaction of secrets, paths and IDs                    [NEW]
data/
  settings/      curated settings catalog
  knowledge/     version-scoped game and component information
tests/
  fixtures/      synthetic or anonymized test data
schemas/         JSON Schema for report and snapshot                    [NEW]
docs/            usage, formats, process guard, source register, decision log [NEW]
LICENSE          MIT license text                                       [NEW r2]
```

The rule engine shall be independent of the CLI, file-system collection and a future GUI. The same facts and the same knowledge version shall give the same assessment.

`[NEW r2]` `[PROPOSAL]` **Single I/O boundary.** Discovery, adapters and the system profile read the host only through one small read-only trait: file reads and metadata, directory listing, environment, executable lookup, and commands given as an explicit program and argument list with a timeout and no shell. It has a real and a fixture implementation, so the same collection code runs against `tests/fixtures/` in tests. The trait has no write, create, delete, shell or network method, so the write-boundary guarantee (§11) is a property of the design as well as of a test. Rules and report rendering perform no host I/O. The PE worker (§8) reads the inspected files in its own process and is the one documented exception. The exact shape of the trait is decided in Phase 1 together with the data model. The idea comes from GameDoc (§12); no code is taken.

`[NEW]` The report and snapshot format has an explicit compatibility policy: the schema version increases on breaking changes, and older snapshots can still be read or rejected with a clear message. JSON Schema is checked in and validated in tests, and all maps and lists are serialized in a stable order. Timestamps and host/user information are kept outside the deterministic assessment data.

`[NEW r2]` JSON is language-neutral: it contains stable English IDs, enum values and typed parameters only, and its correctness never depends on rendered prose. Human-readable text is produced only by the text report, in English, which is the only supported language.

## 5. Data model and the origin of configuration

The following concepts shall be represented explicitly:

- **Game installation:** Identity, store IDs, installation path and identified build/version. `[NEW]` The method used to identify the build/version is recorded (for example the Steam manifest build ID, a GOG/Epic manifest, a PE version resource or a file hash), together with a key that recognizes the same game across launchers and paths (canonicalized path, symlinks, multiple library folders).
- **Launcher instance:** Launcher, native/Flatpak/other installation type, location and integration policy.
- **Launch profile:** Executable, arguments, prefix, runner, wrappers and launch chain.
- **Component identity:** Name, fork, version/revision, file identity and how this was identified. `[NEW]` Distinguish between the runner's own files and copies in the prefix: Proton often updates DLLs in the prefix at startup, and user-installed overrides (manually copied DLLs, `WINEDLLOVERRIDES`) can make the prefix file the effective one. The identity must state which file was identified; the behavior must be verified against the Proton version in question.
- **Feature profile:** APIs, bundled technologies, documented integrations and any replacement libraries. `[NEW]` "Frame generation" is split into identifiable variants (for example DLSS Frame Generation, FSR-based solutions and external tools such as Lossless Scaling; the Faugus configuration on the development machine has a key `lossless-location`, which suggests support for the latter), each with its own detection method. A rule cannot refer to "frame generation" without a variant.
- **System profile:** `[NEW]` GPU vendor and model, driver version, Vulkan/Mesa information, kernel and desktop session (Wayland/X11), with the collection method and source for each item. Missing information is "unknown"; no rule shall assume NVIDIA.
- **Data coverage:** `[NEW]` What was read and what was not (adapter, format version, files, reasons), so that "no findings" can be distinguished from "not examined".
- **Observation:** Value, source, time, scope of validity, collection method and limitations.
- **Collection diagnostics:** `[NEW r2]` `[PROPOSAL]` Every observation records its provenance: the collector or adapter, and the method (file, command, executable lookup, environment variable). An unsuccessful collection attempt (missing command, permission denied, timeout, unreadable or unsupported file) is kept as a diagnostic with a reason instead of being dropped or guessed, and it feeds data coverage and the "unknown" and "unclear" outcomes (§3). Diagnostics pass through the same redaction as observations (§14), and one failing collector never discards what the others observed.
- **Setting definition:** Values, default behavior, implementing component and version-dependent requirements.
- **Assessment:** Rule ID, evidence, unresolved prerequisites, severity and recommendation.
- **Analysis status:** Completed, partial, blocked, aborted or failed.

A game can have several launch profiles. Launch chains must be able to describe, for example:

```text
Steam → Faugus → UMU → Proton → game
Bottles → Wine prefix → GOG Galaxy → game
Heroic → Proton → GOG game
```

Configuration reading shall distinguish between default value, automatic game adaptation, global setting, runner setting, game setting and explicit override. The priority between the layers must follow the verified format and the actual launch chain.

A missing environment variable does not mean "off". A reconstructed value is the expected launch value, not evidence of what a running game process received. Incomprehensible wrappers and dynamic shell logic shall be made visible as unclear; launch commands shall not be executed to find the effect.

`[NEW]` Launch options and launch commands are interpreted with a limited, documented grammar (quoting, `VAR=value`, `%command%`). Command substitution, `$VAR` expansion, `source` and scripts are not interpreted; such parts are marked as unclear.

## 6. Settings catalog and knowledge basis

The catalog shall be able to describe both game-dependent options and options that mainly depend on the runner or the system.

Each rule or piece of information should contain:

- A stable ID and data schema version.
- A source reference, date checked and preferably a fixed tag or commit.
- Relevant game, runner, component and driver versions.
- Requirements, known limitations and interaction with other settings.
- Evidence strength and explicit unknowns.
- Which recommendation can be given when the requirements are met or unclear.
- `[NEW]` Status (`draft` or `source-verified`). "Source-verified" means that the rule has at least one pinned source (tag or commit), a cited location, a date checked and a review by a person. Drafts are not used in recommendations.
- `[NEW]` `[PROPOSAL]` Evidence scale: **A** pinned source code or official documentation for the version in question; **B** official patch notes or release notes without code confirmation; **C** static analysis of files; **D** user report or bug report. The scale shall make "evidence strength" comparable between rules.

`[CORRECTED 2026-11-01]` The catalog targets the full Proton settings and VKD3D environment-variable surface for supported installed versions, including aliases and composite options such as `VKD3D_CONFIG` and `STEAM_COMPAT_CONFIG`. Reusable component definitions supply meaning, values, defaults, prerequisites and interactions. The earlier small, low-latency-first catalog was an implementation narrowing, not the user's intended product scope. Source/applicability review still controls actionable recommendations.

Coverage includes renderer/API/device selection, synchronization, memory/upload/queue behavior, shader caches, presentation/frame caps, compatibility and DLL overrides, feature toggles, display integration and diagnostics. Relevant DXVK/NVAPI, launcher/tool and game settings use the same assessment model. Each supported release needs explicit discovery, semantic and assessment coverage; undiscovered or uninterpreted settings must not disappear behind a curated shortlist. Debug/internal/path controls are classified by purpose rather than treated as universal performance tweaks. Multiple FPS limiters are not automatically an error.

The source basis combines:

1. Official documentation, patch notes and source code.
2. Static analysis and known game configuration formats.
3. Existing automatic adaptations in Proton and UMU/GE-Proton.
4. PCGamingWiki for configuration paths and game information.
5. ProtonDB and bug reports as context-dependent experience.

The MVP should use reusable, version-aware component definitions and source-linked knowledge appropriate to installed releases. Network lookups are permitted with clear user disclosure, provenance and freshness information. A large hand-written per-game catalog is not the primary architecture. User reports shall not automatically be promoted to universal compatibility rules. The [proposed deterministic advisor design](docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md) defines retrieval, caching and review boundaries for approval.

`[NEW]` Knowledge data has its own version (semver and content hash) that is written into every report. In the MVP the data is either built into the binary or read from a versioned directory; not both without a defined priority. License and terms: sources such as PCGamingWiki and ProtonDB have their own terms of use that must be checked before content is stored in `data/knowledge/`; store facts and references (URL, revision, date), not copied text. `[CHANGED r2]` Code from projects with copyleft licenses (several of those mentioned, such as GOverlay and Lutris, are GPL; verify per project) is read only to understand formats and is never copied or closely translated into this project, which is MIT-licensed (§13, §14).

Steam can set game-specific options via `STEAM_COMPAT_CONFIG`, and environment variables can override these. UMU/GE-Proton has protonfixes, including local overrides. Adaptation scripts shall be inspected statically; conditions that cannot be decided remain unclear. `[CHANGED]` In the MVP this means that known adaptations are identified via game ID, file name and version and reported as "adaptation exists; content not interpreted", unless a simple pattern match for named environment variables has been verified with fixtures. Python scripts are never executed. `[NEW]` The project's own defaults must be read from the actual files of the pinned installation, not only from the README, and the format is considered unstable between versions.

## 7. Launcher and tool integrations

Integrations shall discover installed instances and support the policies `auto`, `enabled` and `disabled`. A discovered launcher, a supported format and a successful configuration read are different statuses. Native and Flatpak are registered as separate instances.

**User-approved discovery boundary (2026-10-31):** initial identity/index reads
may occur while games run, so the tool can learn installation paths before a
target guard exists. Only identity fields are used from mixed index/config files.
After selection, configuration is re-read under the target guard; settings,
prefixes and binary contents retain the level-1/2 blocking policy.

The first adapter series is **Steam, Faugus, Lutris and Heroic**, in addition to manual registration. Each adapter must describe which versions, installation types and configuration fields it actually covers.

Broader coverage is planned through the same interface: Bottles, PortProton, CrossOver, itch, Minigalaxy, Rare/Legendary, the Epic client and Windows-based store clients in Wine prefixes. Library front ends, special launchers and older installations can be added on documented need. The selection of launchers shall not depend on which programs the developer personally uses.

Relevant tool data includes GOverlay, MangoHud, Gamescope, GameMode, DXVK, VKD3D and known game configurations. GOverlay configuration is only effective if the launch chain in question actually uses it.

Verified format considerations that shall guide the adapter work:

- **Steam:** `[NEW]` `[OPEN]` Not verified yet, even though Steam is the first adapter. Candidate files that must be checked against a pinned Steam version: `libraryfolders.vdf` (multiple libraries), `appmanifest_<appid>.acf` (build ID), `config.vdf` (selected compatibility tool), `userdata/<id>/config/localconfig.vdf` (launch options; written by Steam while it runs) and compatibility-tool directories. Native Steam and Flatpak Steam (`com.valvesoftware.Steam`) have different root paths and are both present on the development machine (observed 2026-10-31).
- **Faugus 2.5.5:** Game data in the XDG data area; configuration and environment data in the XDG configuration area. Older locations must be handled separately. `[CHANGED]` The version installed on the development machine is 2.5.4, not 2.5.5: the adapter needs an explicit version matrix (2.5.4 and 2.5.5) and a check of whether the paths are the same in both. Observed: `config.json` and `envar.json` under `~/.config/faugus-launcher/` and only images/icons under `~/.local/share/faugus-launcher/`; no game data exists, so game fixtures must be created synthetically. `config.json` has fields for secrets (§14).
- **Lutris:** Inheritance between system, runner and game configuration, and version-dependent directory choices. `[NEW]` Observed for 0.5.22: game, runner and system configuration are under `~/.local/share/lutris/` (`games/*.yml`, `runners/`, `system.yml`) together with the SQLite file `pga.db`; `~/.config/lutris/` does not exist.
- **Heroic:** Global defaults and game-specific data; multiple stores and the field `enviromentOptions` with this actual spelling. `[NEW]` Heroic 2.22.4 is installed, but `~/.config/heroic` does not exist (never started), and the Flatpak variant is not installed: no real fixture locally; paths for native and Flatpak must be source-verified.
- **GOverlay 1.9.4:** Game-specific `bgmod.conf`, `[Env]`, `GOVERLAY_TWEAKS` and the wrapper's participation must be seen together.
- **MangoHud:** The lookup order must be verified per version. All configuration files found shall not be merged without further consideration. `[NEW]` The installed release is 0.8.4; the pinned commit in §12 must be tied to a release before the rule is used.
- **Floating runner choices:** A name such as "Proton-CachyOS Latest" is not an identified component version.

`[NEW]` **Safe reading of launcher and game configuration:**

- Open everything read-only, set limits on file size and directory depth, and record symlinks that point outside the expected area instead of silently following them.
- SQLite data (for example Lutris `pga.db`) is not opened in a way that can create journal/WAL files or take a write lock. Read a copy in the program's own area, or use read-only/immutable mode; the choice is documented per adapter.
- Launchers can write to the files while we read (Steam `localconfig.vdf`, Faugus, Heroic). Record size, modification time and hash before and after reading; on change the analysis is marked partial or the file is re-read, never silently used.
- An unknown format version or unexpected schema gives "unclear" with a rationale, not a best guess.
- The adapter's coverage declaration (versions, installation types, fields, fixtures) is a tested part of the adapter, not just documentation.
- `[NEW r2]` Everything is read as the normal user. A file or directory that is not readable (permissions) is recorded as a coverage gap with the reason; it is never worked around and never retried with elevated rights.

## 8. Static analysis and process guard

The supervisor shall monitor run status independently of the worker process that inspects files.

`[NEW]` **Analysis levels and blocking.** "Block analysis" in §2 does not apply equally to everything the tool does:

| Level | Content | While the game is running or insight is missing |
| --- | --- | --- |
| 0 | Evaluate rules against stored facts; show and compare existing snapshots | Allowed (no files in game/launcher areas are read) |
| 1 | Read launcher, prefix and tool configuration | `[CHANGED r2]` Blocked in the MVP (decided). Controlled by a single policy value, `level1_while_running` (name is a `[PROPOSAL]`), whose only MVP value is `block`. Loosening it later is additive and non-breaking. |
| 2 | Inspect the game directory and DLL/EXE in the worker process | Blocked |

Level 0 provides a useful degraded mode without touching game files (including re-assessing a stored snapshot against a new rule version). `[CHANGED r2]` Blocking level 1 is decided: it ties every read of level-1 data to a verified "not running" status, which keeps facts in snapshots consistent (§9). Level 1 does not touch game files, so the anti-cheat argument applies to level 2 only; for level 1 the reason is consistency.

`[NEW r2]` **Definition of "running".** The game counts as running only when a process in the target game's process tree is detected. The tree consists of the processes identified as the target game (by the signals in the contract below) and their ancestors and descendants in the launch chain, found through the parent/child relations in `stat` (for example wrappers, `reaper`, `umu-run`, `proton`, `pressure-vessel` and the game process itself). The launcher client (for example the Steam client or the Faugus window), other games and unrelated programs do not count. Missing process insight is never read as "not running" (see the contract below).

Analysis flow:

1. Identify the target game and the available process identifiers.
2. Check run status and the quality of process insight before inspection.
3. Start process monitoring and perform a new status check before file jobs are released.
4. Read permitted metadata and configuration; inspect DLL/EXE in a separate worker process.
5. If game start is detected: stop new jobs and terminate the analysis worker if needed.
6. Mark the report as aborted and state which parts, if any, had been completely examined.
7. Require a new status check for a later analysis.

Worker processes shall have limits on file size, resource use and time. Malformed PE files, crashes and hangs shall not lock the supervisor. Results must be tied to file identity; files that change during inspection shall give an incomplete or invalid analysis basis.

`[NEW]` **Worker process hardening:**

- A separate process with read-only file access, resource limits (CPU time, address space, file size), a wall-clock timeout, its own process group that can be terminated as a whole, and automatic termination if the supervisor dies.
- File identity (device, inode, size, modification time and hash) is recorded before and after for each inspected file; a mismatch invalidates the result.
- Communication through a simple, versioned message protocol (for example JSON lines) with size limits. The supervisor treats everything the worker returns as untrusted data.
- `[PROPOSAL]` Extra hardening (Landlock, seccomp) is evaluated in Phase 2; it is not an MVP requirement.

Process detection must support more than just an executable file name where metadata is available. Permissions, containers, namespaces and launch wrappers can limit detection. An observation window and a startup race cannot be eliminated completely. The limitations shall be documented, and the solution shall not be marketed with an anti-cheat guarantee. Short-lived helper processes that outlive the game (for example a lingering `wineserver`) cannot be attributed to the game from allowlisted data; this is a documented limitation.

`[NEW]` **Process guard contract.** Completion criterion 6 (§11) requires a written, testable contract:

- **States:** `Ready → Preflight → Monitoring → Inspecting → Completed | Aborted | Blocked | Failed`, matching the analysis statuses in §5. All transitions are logged in the report.
- **Measurable guarantees:** the maximum time from observed start to new file jobs being stopped, and to the worker being terminated; no new files are opened after a detected start. `[PROPOSAL]` Starting values: polling at most every 250 ms, new jobs stopped immediately, worker terminated within 1 s. Calibrated in the probe.
- **Process identity:** `[CHANGED r2]` (PID, start time from `/proc/<pid>/stat`) to avoid PID reuse. Identification uses more than the file name, but only data from the allowlist below: `exe`, the command line (Wine/Proton often show `Z:\...\game.exe`), the working directory, the cgroup, and parent/child relations from `stat`. The earlier clause "whether the process has open files or mapped modules in the game directory" is removed: it required `fd` and `maps`, which are not on the allowlist. Both are post-MVP candidates.
- **Privileges and scope:** `[NEW r2]` Detection works unprivileged, as the normal user, and considers only processes of the same user. The same-user check uses the real UID from `status` (the `Uid:` line), not the ownership of the `/proc/<pid>` directory, because that directory is typically owned by root for non-dumpable processes (to be verified in the Phase 0 probe). Other users' processes are not read and are never classified.
- **Allowlist:** `[CHANGED r2]` `/proc/<pid>/{stat,status,cmdline,cgroup}` and the symlinks `exe` and `cwd`. Forbidden: `/proc/<pid>/mem`, `ptrace`, `process_vm_readv` and any other read of process memory contents. This sharpens "reading of process memory" in §2: technically the kernel serves `cmdline` from the process's address space, so the line is drawn by an allowlist of `/proc` files, not by principle. `environ` is not on the allowlist. It may be added only if the Phase 0 probe (b) shows that the allowlist cannot detect the launch chains of the first four adapters; if added, it is same-user only, match-only against a fixed list of keys (for example `SteamAppId`, `UMU_ID`, `WINEPREFIX`), and values are never stored, logged or serialized (§14). `maps` and `fd` are outside the MVP.
- **Behavior when a process is not readable:** `[NEW r2]`

| Situation | Behavior |
| --- | --- |
| The process exits between listing and reading (ENOENT/ESRCH) | Ignored; re-evaluated at the next poll. Not an error. |
| `exe` or `cwd` is denied (EACCES; typically a non-dumpable same-user process) | Classified from `stat`, `status`, `cmdline` and `cgroup` only. Coverage records "partial insight" for that process. It still counts as part of the tree if those signals match. |
| `stat`, `status`, `cmdline` or `cgroup` is unreadable for a same-user process that did not simply vanish | Insight is missing: **Blocked** (fail-closed), because the guard cannot rule out that the process belongs to the target tree. |
| Another user's process, a kernel thread (no `cmdline`) or a zombie | Not considered. |

- **Fail-closed preflight:** `[CHANGED r2]` Because only same-user processes are considered, `hidepid` and other users' processes matter only if they hide the user's own processes. The preflight must confirm that the process list is plausibly the host's: the program's own process and its parent are visible, PID 1 is an init system, known sandbox markers (for example `/.flatpak-info`, `/run/.containerenv`) are absent, and the launcher's processes are visible when expected. These checks are heuristics (`[PROPOSAL]`, verified in the Phase 0 probe). A container, PID namespace or sandbox (for example Flatpak) without access to the host's processes gives "blocked", not "not running".
- **Early signals in the launch chain** (must be verified per launcher and version before use): launcher/wrapper processes (for example `reaper`, `umu-run`, the `proton` script, `pressure-vessel`), Steam's registration of the running app and the launcher's own state files. They are extra warnings, not a replacement for detecting the game process itself.
- **Mechanism** `[OPEN]`: `[CHANGED r2]` the MVP mechanism must work unprivileged. Polling of `/proc` is the baseline and the fallback for every other mechanism. The probe in Phase 0/2 compares it with inotify on the game's executable files and, as opt-in accelerators only, mechanisms that usually need elevated privileges (netlink proc connector, fanotify), measuring detection latency, CPU use and required privileges.
- **Privileges and elevation (opt-in):** `[NEW r2]`
  - Nothing in the MVP requires root. A feature that would require elevated privileges stays out of the MVP unless it is optional, has an unprivileged fallback, and follows the rules below.
  - Elevation is opt-in only: never automatic, and never in non-interactive use (no TTY, JSON pipelines, CI), where the answer is always "declined".
  - Before asking, the program tells the user in plain language (1) what it intends to achieve with admin access, (2) what it will touch (files, processes, system interfaces) and (3) what still works if the user declines (graceful degradation).
  - Elevation applies to a single, narrowly scoped helper action, not to the whole program. The program never installs setuid binaries or file capabilities and never caches credentials.
  - Declining, or failing to elevate, is recorded in the report as a coverage gap ("capability declined") and gives at worst a partial result. It never fails the analysis and never weakens the guard: the unprivileged baseline stays in force.
  - `[OPEN]` The elevation mechanism (for example polkit/`pkexec`) is not chosen; nothing in the MVP needs it.
- **CLI exit codes** `[PROPOSAL]`: 0 completed, 1 internal error, 2 usage error, 3 partial, 4 blocked, 5 aborted. JSON is written to stdout and diagnostics to stderr, so that status can be told apart from errors.

Existing logs can be read after the game has ended. Historical observations must be tied to the correct run and the known configuration; an old log is not automatically evidence of the current setup.

## 9. Snapshots and change history

The MVP shall be able to store normalized analyses in the program's own data directory and compare two analyses of the same game/setup.

The comparison shall show:

- Changed settings and where the values come from.
- Changed game build, runner, components and relevant system information.
- New, changed and removed assessments.
- Whether the change is due to the setup, the data coverage or an updated rule/knowledge version.
- Whether a snapshot was partial or aborted.

The user shall be able to mark a snapshot as "setup that worked well". This is the user's experience, not an automatic confirmation of optimality. Comparison of recommendations must preserve which rule version produced each report.

`[NEW]` **Identity and storage:**

- The comparison key for "same game/setup" (game identity, launch profile ID and machine ID without personal data) is defined in the data model.
- Snapshots are immutable files with a content hash. User marking ("setup that worked well") and notes are stored separately, so the snapshot itself does not change.
- Older schema versions can be read or rejected with a clear message. A stored snapshot can be re-assessed against a new rule/knowledge version without reading game files (analysis level 0, §8).
- No automatic deletion in the MVP. `[CHANGED r2]` Own files follow the XDG directories (`$XDG_DATA_HOME/gamesetupadvisor/`, `$XDG_CONFIG_HOME/gamesetupadvisor/`, `$XDG_STATE_HOME/gamesetupadvisor/`), and the tool writes only there. `[CLARIFIED r2]` `gamesetupadvisor` is the internal ID derived from the project name GameSetupAdvisor (§13) and is fixed, because renaming it later would require migrating stored snapshots. Everything lives under the user's own directories; no system-wide installation or root-owned location is used.
- Snapshots contain only redacted data (§14).
- `[NEW r2]` Because level 1 is blocked while the game runs (§8), every fact from levels 1 and 2 in a snapshot was read under a verified "not running" status; the snapshot records that status check (time and result).

## 10. Implementation phases

### Phase 0 – Setup and clarifications `[NEW]`

- Create version control (git), `README.md`, the MIT `LICENSE` file and `license = "MIT"` in `Cargo.toml` `[CHANGED r2]` (the license is decided; only the copyright holder line remains), `rust-toolchain.toml` pinned to stable 1.99.1 with `rust-version = "1.99.1"`, the Cargo project (lib + bin), the quality gate (`cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`) and simple CI.
- `[CLARIFIED r2]` The project name is decided: GameSetupAdvisor (§13). Use `gamesetupadvisor` for the crate, internal ID, XDG directories and binary, and `GameSetupAdvisor` as the display name; the short binary alias is `gsadvisor`. The remote repository already exists as `p1tcode/GameSetupAdvisor` (MIT `LICENSE` only): connect the local project to it, reuse that `LICENSE` and check its copyright holder line. Re-run the collision check just before the first publish. Apply the wording and non-affiliation rules of §14 to the README and to the repository and crate descriptions.
- `[NEW r2]` Record the repository conventions: English only (code, identifiers, comments, CLI output, reports, catalog text, README/docs, commit messages); unprivileged operation; the `cargo deny` license allow-list (§4).
- Create `docs/` with a source register (source, pinned revision, date checked), a decision log for the §13 choices and a skeleton for a coverage overview.
- `[CHANGED r2]` Report language is decided: English only, with no localization layer; rule, field and enum IDs are English and stable.
- Choose and document the starting set of settings/rules (§6) and the version model per component family.
- Time-boxed probes that only produce decision notes (no production code): (a) PE parsers on imports, exports and version resources; (b) mechanisms for process detection (§8), `[CHANGED r2]` including whether the unprivileged allowlist suffices for the launch chains of the first four adapters (this decides whether `environ` is ever added), how non-dumpable same-user processes behave, and whether the real UID from `status` is the right same-user check; (c) Steam and Faugus formats read from the development machine and turned into anonymized, synthetic fixtures.
- Map which launcher versions and installation types exist locally (§7) and what must be created synthetically.

Deliverable: The repository builds and runs the quality gate; the §13 choices that block Phase 1 are decided and documented.

### Phase 1 – Vertical core

Engineering status: implemented (2026-10-31). Source/applicability approval is
pending; hypothetical reviewed rules are tested without enabling recommendations
in the production catalog. `check` remains level 0; Phase 2 adds separate collection.

- Create the Cargo project, typed models and a versioned report format. `[CHANGED]` Project setup moves to Phase 0; what remains here are the models and the format.
- Build the settings catalog and a pure rule engine with a small set of verified rules.
- Build the CLI for manual game registration, report and JSON export.
- Also show relevant options that are not already set.
- Use synthetic observations to verify the whole report chain.
- `[NEW]` Define JSON Schema, the compatibility policy, golden tests (text and JSON) and CLI exit codes (§8) already here.
- `[NEW]` Include a thin real input so that the model is tried against real data early: manual registration with launch options and environment variables supplied by the user, with a parser for launch options (§5).
- `[NEW]` Build the regression scenario from §1 as a synthetic fixture, both as "possible conflict" (prerequisites met) and as "unclear" (component revision or frame-generation variant unknown).

Deliverable: An assessment can be explained from the report back to facts, rule and source, without reading files in game or launcher areas.

### Phase 2 – Process guard and PE probe

Engineering status: implemented (2026-10-31), with explicit manual file selections
and synthetic target verification. Real Steam/Faugus/Lutris/Heroic launch-chain
coverage remains unverified and is reported as a gap. See `docs/process-guard.md`
and `docs/phase2.md` for the bounded contract, measured checks and limitations.

- Implement the supervisor, run status, abort and worker process.
- Compare relevant PE parsers on imports, exports, version resources and malformed files.
- Choose the parser based on the probe, not only on the library's feature list.
- Connect controlled static inspection to the data model.
- `[NEW]` Write the process guard contract (§8) as a document and as tests before the implementation; calibrate the time limits.
- `[NEW]` Harden the worker process (resource limits, timeout, process group, file identity) and test with malformed, huge and hanging fixtures.
- `[NEW]` Generate minimal PE fixtures programmatically (real game DLLs cannot be checked in) and fuzz the chosen parser.
- `[NEW]` Wire in the analysis levels (§8) and the CLI status codes. `[CHANGED r2]` This includes the level-1 policy value (`block`), the `/proc` allowlist, the same-user rule and the unreadable-process behavior table, all running unprivileged.
- `[NEW]` The phase does not need adapters: manual registration from Phase 1 supplies the game path. It can therefore overlap with the end of Phase 1, as long as the contract (§8) is written first.

Deliverable: Real inspection is blocked while the game runs and is aborted when a game start is detected.

### Phase 3 – Configuration and adapters

Implemented within the [Phase 3 contract](docs/phase3.md): automatic discovery,
per-instance policies, guarded selected-game collection, automatic binary selection,
source/provenance-bearing combined reports, system fixtures and read-only/lifecycle
checks. Lutris/Heroic use the cut line below. Full format/runtime coverage is not
claimed; unsupported sources and identities remain explicit unknowns.

Phase 3 follow-up: Steam appinfo v28/v29 compatibility precedence and literal
GOverlay/wrapper chains are collected offline under the guard. Discovery separates
support tools and labels Lutris filename fallbacks; automatic text reports expose
readable values, provenance and gaps. These improvements address the observed
local workflow issues, while real launcher startup-chain verification remains open.
Lutris discovery now uses a bounded in-memory library-index copy to exclude hidden
and orphan configurations, matching visible installed entries instead of merging
equal titles. Configuration-only fallback is explicit when the index is absent.
Automatic v2 reports add an offline DXVK-NVAPI 0.9.2/0.9.3 artifact reference and
version-scoped OMM/Reflex context, with guarded NVAPI candidate priority and modern
Proton layouts. Effective component selection and prerequisite satisfaction remain
unknown; this factual catalog does not promote unreviewed recommendation rules.

- **Required normal workflow (user clarification):** select a discovered game and
  collect its supported configuration, runner/component identity, system details
  and relevant static evidence automatically. Manually entering those values or
  selecting every DLL/EXE is not the intended user workflow. The Phase 1/2 commands
  are development/fallback interfaces, not a completed automatic assessment.
- Feed automatically collected facts into one assessment, retaining their source,
  collection status and included/configured/historical meaning. Keep level-0
  stored-fact assessment available. Manual input remains optional and explicitly
  labelled; users are not required to fill every unknown field.
- Determine fields from supported sources only. An unsupported format or a fact
  that cannot reliably be inferred remains unknown with an explanation, rather
  than requiring the user to research component revisions or runtime integration.
- **Implemented prerequisite:** bounded large-PE handling replaces the former
  64 MiB whole-file ceiling with streaming hashes and a bounded PE-data cache.
  Synthetic files through 1 GiB and the 81.2 MiB Space Marine 2 retail executable
  parse under the existing guard, identity and worker resource limits. See
  [large-file handling](docs/large-pe.md). This is static-file coverage, not a
  completed automatic game assessment.
- Implement the launcher registry, instance discovery and integration policy.
- Deliver Steam, Faugus, Lutris and Heroic step by step with fixture-verified format coverage.
- Identify launch profiles, runner, prefix and component versions.
- Read verified GOverlay/tool formats and a small documented set of game configurations.
- Preserve inheritance, overrides and unclear parts of the launch chain.
- `[NEW]` `[PROPOSAL]` Order: Steam and Faugus first (they cover the launch chain in §5 and the development machine), then Lutris and Heroic. Each adapter is delivered with a coverage declaration and fixtures per supported version (§7).
- `[NEW]` Safe reading (§7), including SQLite and concurrent writes, and redaction (§14) from the first adapter. `[NEW r2]` Adapters read as the normal user; unreadable files become coverage gaps, never elevation requests.
- `[NEW]` System profile (GPU, driver, Vulkan/Mesa) as a separate collection with synthetic fixtures for NVIDIA, AMD and Intel. The core is tested against all of them even though only NVIDIA exists locally.
- `[NEW]` Cut line: if scope is under pressure, Lutris and Heroic are delivered with discovery, limited reading and explicit coverage rather than full format coverage. Completion criterion 2 is then met within documented coverage per adapter.

Deliverable: The user selects a discovered game; supported launcher configuration,
system data and static evidence are collected automatically and feed the same
analysis/report model, without manual transcription of settings or component data.

### Phase 4 – Recommendations and history

History slice implemented: explicit guarded snapshot capture, immutable redacted
content-addressed storage, separate user experience marks, provenance-aware
comparison and offline reassessment with current catalogs. Snapshot v1 embeds
automatic v2; unsupported earlier formats are rejected clearly. See
[history contracts](docs/history.md). The earlier saved-frame-generation exclusion
is suspended after an applicability audit; all four original settings rules withhold
advice. Recommendation review and adaptation identification remain open.
Same-setting conflict resolution and
evidence ranking are implemented with explicit withheld candidates, deterministic
ordering and backward-compatible snapshot metadata; see [rule resolution](docs/rule-resolution.md).

- Connect feature profile, catalog, system requirements and configuration to combination rules.
- Include identifiable automatic game adaptations. `[CHANGED]` Limited as described in §6: identify, do not interpret scripts.
- Implement snapshots, user marking and comparison, including reading older schema versions (§9).
- Show data coverage and missing basis explicitly.
- `[NEW]` Implement conflict resolution and ranking between rules (§3).

Deliverable: The user sees what is applicable, how the setup is assessed and what has changed.

### Phase 5 – MVP validation and documentation

- Validate representative games/setups and version boundaries without starting games through the tool.
- Complete the necessary parser, adapter, rule and abort tests.
- Document usage, supported formats, the limitations of the process guard and the validity scope of the sources. `[CHANGED]` Documentation is maintained continuously from Phase 0 (see the common definition of done); here it is completed and quality-assured.
- Deliver a runnable CLI and example reports with clearly marked example data.
- `[NEW]` Manual, read-only validation against real installations on the development machine (not in CI), with before/after comparison of file trees.
- `[NEW]` Check that the coverage overview and the source register are up to date, that all rules have pinned sources, and that no fixture or example report contains secrets or personal data.
- `[NEW]` Reproducible build from a clean checkout with the documented Rust version.
- `[NEW r2]` Verify the no-root criterion (completion criterion 11) on the development machine and in CI.

### Common definition of done for each phase `[NEW]`

- The quality gate is green, and new failure modes have tests.
- `docs/`, the source register and the coverage overview are updated for what was delivered.
- Open choices in §13 are updated in the decision log.
- The tool does not write outside the program's own areas (§2).
- `[NEW r2]` The program works as a normal user; no new code path requires elevated privileges (§2, §8).
- The status line at the top of this plan is updated.

## 11. Test strategy and completion criteria

Tests shall cover real failure modes and contracts:

- **Evidence semantics:** Missing evidence is not confused with missing support; included, configured and observed are kept separate. `[NEW]` Applies to all rules: for each rule it is tested that absence of evidence gives "unclear", never "not relevant" or "disabled".
- **Rules:** Prerequisites, version boundaries, contradictory facts and documented combinations. `[NEW]` Conflict resolution between rules, and that draft rules (§6) do not give recommendations.
- `[NEW]` **Version comparison:** Table and property tests per component family (Proton/GE/CachyOS, DXVK, VKD3D, Wine, driver, Mesa), including an unknown format that gives "unclear".
- **Adapters:** Inheritance, overrides, alternative directories, native/Flatpak and unknown formats. `[NEW]` Fixtures per supported launcher version (for Faugus both 2.5.4 and 2.5.5), concurrent writes during reading, and SQLite reading without new journal/WAL files.
- **PE analysis:** Representative imports/exports/resources, truncated and malformed files, and resource limits. `[NEW]` Fixtures are generated programmatically, or taken from freely redistributable components with a verified license; proprietary game and DLSS DLLs are not checked in. The parser is fuzzed.
- **Process guard:** Target already running, start during inspection, missing process insight and a hanging worker process. Use synthetic target processes. `[CHANGED r2]` Tests run without elevated privileges in CI. Cases with another user's processes cannot be created without a second user and are covered through an injectable `/proc` root (a fake process table), as is an unreadable `stat` (must give "blocked"). A synthetic same-user process made non-dumpable with `prctl(PR_SET_DUMPABLE, 0)` covers the "`exe`/`cwd` denied" row (classified from the remaining signals, coverage records partial insight). Detection latency is measured against the limits in the contract (§8).
- `[NEW r2]` **Level-1 policy:** With a synthetic target running, every level-1 read is refused with status "blocked" (exit code 4) while level 0 still works; a running process that is not part of the target tree (for example a fake launcher client or an unrelated program) does not block; missing insight blocks.
- **Write boundaries:** Game and launcher fixtures are identical before and after analysis; writing happens only in the program's own permitted areas. `[CHANGED]` "Identical" means the same content, file mode and modification time for each file and the same file-tree structure; access time is ignored, since reading changes it. `[NEW r2]` `[PROPOSAL]` Extra technique: run the analysis in a mount namespace created with `unshare -r -m` (a user namespace plus a mount namespace, no real privileges), in which the fixture trees (games, launchers, prefixes, a mock `$HOME`) are bind-mounted read-only and only the program's own XDG directories are a writable temporary directory. Any other write then fails with a read-only error and fails the test. Inside `-r` the process sees UID 0; the UID-dependent tests (the same-user check in §8 and the no-root test below) therefore run outside this namespace, or the program is started in a nested user namespace that maps the real UID back (verified on the development machine with util-linux 2.42). This needs unprivileged user namespaces, which a kernel setting or distribution policy can disable. Fallback: if the namespace cannot be created, the test reports "skipped: no user namespaces" visibly (never as a silent pass), and the content, mode, modification-time and tree comparison above remains the guarantee and always runs. At least one CI job must support user namespaces and fails if this test is skipped there; local runs may skip. The namespace test complements the comparison and does not replace it: a read-only mount only catches writes to the mounted trees, while the comparison also catches changes anywhere in the fixtures. The technique is taken from GameDoc's read-only test (§12).
- **Reports:** Stable JSON schema, deterministic assessments and meaningful differences between snapshots. `[NEW]` JSON is validated against JSON Schema, the text report has golden files, and CLI exit codes and the separation of stdout and stderr are tested (`assert_cmd`).
- `[NEW]` **Secrets and privacy:** Fixtures with synthetic secrets (API key, token, username, home path) must not appear in the report, JSON or snapshot (§14). `[NEW r2]` The same holds for full command lines and any environment values seen by the process guard.
- `[CORRECTED 2026-11-01]` **Knowledge networking:** test declared lookups, source/version matching, failed refreshes and deterministic cached assessment. Explicit offline operation and history-only commands open no network connections. Existing network-less checks continue to cover those paths when networking is introduced.
- `[NEW]` **System profile:** Synthetic fixtures for NVIDIA, AMD and Intel and for missing driver insight, so that rules do not assume one vendor.
- `[NEW r2]` **Unprivileged operation:** The full test suite and a smoke run of every MVP command run in CI as a non-root user. A test asserts that the effective UID is not 0 and that the effective capability set (`CapEff` in `/proc/self/status`) is empty, and that no command spawns `sudo`, `pkexec` or `su` (checked with stand-in executables on `PATH` that record any invocation). If an elevated capability is ever added, additional tests cover the disclosure text (goal, what is touched, what still works if declined), the non-interactive "declined" default and the graceful-degradation path.
- `[NEW]` **Real machine (manual, not CI):** Read-only run against the development machine's installations with before/after comparison of file trees (Phase 5).

The MVP is considered complete when it:

1. Shows available and applicable settings with prerequisites for an identified game/setup.
2. Discovers games and automatically reads their actual configuration through the first four adapters within documented format coverage. An assessment must not depend on the user manually transcribing settings, hardware or component versions, or selecting individual binaries. Optional manual registration remains a fallback, with uncertainty preserved for unsupported sources.
3. Explains at least one source-verified combination limitation and handles a corresponding unclear case correctly. `[CLARIFIED]` A "corresponding unclear case" is the same rule with a missing prerequisite (for example an unknown component revision or frame-generation variant), which gives "unclear" with an explanation, neither "ok" nor "conflict".
4. Shows defaults, overrides and identifiable automatic adaptations with their origin.
5. Gives manual recommendations with sources and uncertainty, also when the recommendation is to keep the default.
6. Blocks or aborts inspection according to the process guard's defined contract. `[CHANGED]` The contract is written (§8), and measured detection latency stays within the documented limits.
7. Delivers a readable report, JSON, snapshots and comparison.
8. Has documented coverage and passing relevant tests. `[NEW]` The coverage overview and the source register are up to date.
9. `[NEW]` No report, snapshot or fixture contains secrets or personal data beyond what is explicitly permitted (§14).
10. `[NEW]` The project builds and tests from a clean checkout with documented commands.
11. `[NEW r2]` Everything in the MVP works unprivileged as the normal user: no root, no capabilities and no setuid helpers. CI runs the full test suite and a smoke run as a non-root user with an empty effective capability set, and no MVP code path attempts privilege escalation (`sudo`, `pkexec`, `su`). Any capability that may later need elevation is opt-in, discloses its purpose, scope and fallback before asking, and leaves the core fully working when declined.

## 12. Key research findings and sources

The sources below are the basis for further implementation checks. Moving branches should be replaced with fixed revisions when a rule or adapter is built.

`[NEW]` Known weaknesses of the source list:

- The Proton link points to the branch `proton_11.0` (moving) and must be pinned to a commit.
- The links and line anchors were not re-verified in the 2026-10-31 revision. Each must be checked against a pinned revision when the rule or adapter is built, with the date checked recorded in the source register (`docs/`).
- The Faugus source is 2.5.5, while 2.5.4 is installed locally (§7). The MangoHud source is a commit, while the installed release is 0.8.4; the relationship between them has not been checked.
- Sources that are missing and must be added when an adapter or module is built: Steam's file formats (official or pinned source-based documentation), Heroic configuration for the pinned version, the PE/COFF specification, the `proc(5)` manual for process insight (including the ownership of `/proc/<pid>` for non-dumpable processes) and the license terms of PCGamingWiki and ProtonDB.

- [Proton 11 – configuration options and STEAM_COMPAT_CONFIG](https://github.com/ValveSoftware/Proton/blob/proton_11.0/README.md): Documents existing game adaptations and the overriding effect of environment variables.
- [UMU protonfixes](https://github.com/loathingKernel/umu-protonfixes): Game-specific and local adaptations for, among others, UMU/GE-Proton.
- [GOverlay 1.9.4 – low-latency option](https://github.com/benjamimgois/goverlay/blob/1.9.4/tweaks_md3.pas#L2124-L2128): Sets both `PROTON_VKD3D_LOWLATENCY=1` and `PROTON_DXVK_LOWLATENCY=1` in the code examined.
- [GOverlay 1.9.4 – wrapper and environment settings](https://github.com/benjamimgois/goverlay/blob/1.9.4/bgmod.lpr#L3114-L3143): Relevant for whether stored tweaks take part in startup.
- [Proton-CachyOS cachyos-11.0-20261015-slr](https://github.com/CachyOS/proton-cachyos/blob/cachyos-11.0-20261015-slr/proton#L1214-L1218): The choice of the low-latency component depends on a setting and on the component directory existing.
- [VKD3D-low-latency, revision f4e0518cdd35fee0629e25367422bcbc17cbc122](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md): Describes Reflex or waitable DXGI swapchains as activation paths and frame generation as not supported in this revision. A missing Reflex alone is therefore not a general conflict rule. `VKD3D_LOW_LATENCY_OFFSET` is separate tuning and must not be confused with the component selector.
- [Faugus 2.5.5 – paths](https://github.com/Faugus/faugus-launcher/blob/2.5.5/faugus/path_manager.py#L169-L175).
- [Lutris v0.5.22](https://github.com/lutris/lutris/tree/v0.5.22) and [Heroic v2.22.4](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/tree/v2.22.4): Starting point for version-scoped configuration adapters.
- [MangoHud – configuration lookup examined](https://github.com/flightlessmango/MangoHud/blob/4bf65ade2fa49f97933c4d67cbb59c5e796e33fe/src/config.cpp#L101-L131): The code examined selects one configuration file rather than merging all findings.
- [Space Marine 2, patch 8.0](https://community.focus-entmt.com/focus-entertainment/space-marine-2/blogs/230-patch-notes-8-0): Documents game features, but does not establish the Linux compatibility of a specific configuration.

### Related projects

- [ProtonShift](https://github.com/I4cTime/protonshift): Documents profiles, game fixes and a static "Launch check". Relevant diagnostic overlap and a reference for the configuration model.
- [ProtonPlus](https://github.com/Vysp3r/ProtonPlus): Documents compatibility tools, launcher discovery, launch options and MangoHud setup.
- [nvproton](https://github.com/GhostKellz/nvproton): The README describes YAML game profiles and automation. The project is marked experimental; documented claims are not a verification of actual effect.
- [TinkerGame](https://github.com/360900/tinkergame): Reference for launch and tool configuration.
- [Linux Game Benchmark](https://github.com/taaderbe/linuxgamebench): Reference for measurements and existing logs in case of a later extension.
- `[NEW r2]` [GameDoc](https://github.com/walidbi200/GameDoc) (crate `gamedoc`, MIT; checked 2026-10-31): Read-only, whole-system Linux gaming diagnostics with a 0–100 score and terminal, Markdown and JSON output. It has five rules (Vulkan, Proton runtime, Steam library, GameMode daemon, CPU governor), and Steam is the only launcher so far. It has no per-game analysis, Wine/DXVK/VKD3D checks, PE inspection or process guard. Maintenance is weak: one author, last commit 2026-08-01, no stars, and crates.io at 0.2.0 while GitHub has v0.3.0. It is a complement, not a competitor: it asks "is my stack healthy?", this tool asks "is this game's setup right?". It is used as a source of ideas only, never as code or a dependency; the ideas are marked `[PROPOSAL]` in §3, §4, §5 and §11.

The review shows overlapping features. It does not establish that no other solution can cover the whole goal.

## 13. Open technical choices

### Decided in revision 2 `[NEW r2]`

| Choice | Decision | Sections |
| --- | --- | --- |
| Analysis level 1 while the game runs | Blocked in the MVP, via a single policy value (`level1_while_running = block`). "Running" = the target game's process tree only. | §2, §8 |
| Privileges | No root or admin rights required; everything in the MVP works as the normal user. Elevation is opt-in, with plain-language disclosure of goal, scope and fallback, and graceful degradation. The mechanism is not chosen and not needed in the MVP. | §2, §8, §14 |
| Allowed process insight | Allowlist: `/proc/<pid>/{stat,status,cmdline,cgroup}` plus the `exe` and `cwd` symlinks, same-user processes only. `mem`, `ptrace`, `process_vm_readv`, `maps` and `fd` are out. `environ` is added only if the Phase 0 probe (b) proves it necessary, and then match-only and never stored. Behavior for unreadable processes is defined in §8. | §2, §8, §14 |
| Report language | English only; no localization layer; JSON is language-neutral. | §2, §4 |
| License | MIT only (not dual-licensed). | §4, §10 (Phase 0), §14 |
| MSRV and toolchain | Stable 1.99.1: `rust-toolchain.toml` and `rust-version = "1.99.1"`. No conflict was found with the MIT decision or the installed toolchain. | §4, §10 (Phase 0) |
| Project name and binary alias `[CLARIFIED r2]` | GameSetupAdvisor. Crate, internal ID, XDG directories and full binary: `gamesetupadvisor`. Short binary alias: `gsadvisor`. "for Linux" is descriptive wording only, so no Linux Foundation sublicense is needed. Wording and non-affiliation rules are in §14. | §4, §9, §10 (Phase 0), §13, §14, §15 |

### Still open

Phase 0 implementation note (2026-10-31): `docs/decisions.md` and `docs/catalog.md`
now settle the alias installation (two binary targets), initial rule representation
(Rust functions with TOML metadata), initial built-in knowledge source and the
conservative component-family version policy. The original items below remain as
historical planning context; follow-up work and decisions are tracked in those docs.

- PE parser and possibly a supplementary parser for version resources.
- Concrete method, interval and identity basis for process detection `[CHANGED r2]` (the unprivileged baseline and the allowlist are decided; the mechanism comparison remains, §8).
- First documented game configuration formats and the exact starting set of settings.
- How source and rule data are updated and versioned after the local MVP catalog.
- Final CLI subcommand and option names (the binary names are decided) and internal module layout.
- `[NEW r2]` How the decided alias `gsadvisor` is installed: a second `[[bin]]` target with the same entry point, or a packaging symlink. Only the mechanism is open; the names are decided (see above). Settled in Phase 0 together with the form of the worker process.
- `[NEW]` Rule representation: rules as Rust code with data in tables, or a data-driven rule language (TOML/JSON). This also decides how version bounds are expressed.
- `[NEW]` Version model per component family and handling of unknown formats (Phase 0).
- `[NEW]` Method for the system profile (GPU, driver, Vulkan, Wayland/X11): reading `/proc` and `/sys` and files, or external tools with a timeout. `[NEW r2]` Must work unprivileged.
- `[NEW]` Method for identifying the game build per store (§5).
- `[NEW]` `[CHANGED r2]` Process guard contract and mechanism (§8). Level-1 blocking and the allowed `/proc` insight are decided (see above).
- `[NEW r2]` `[OPEN]` Elevation mechanism (for example polkit/`pkexec`), only if a capability ever needs it. Post-MVP; nothing in the MVP requires it.
- `[NEW]` The form of the worker process (subcommand or separate binary) and any Landlock/seccomp hardening.
- `[NEW]` The format basis and pinned version of the Steam adapter (§7).
- `[NEW]` Redaction policy and sharing mode for reports and snapshots (§14), and the compatibility policy for the schema (§4).

These choices are settled through targeted technical probes. `[CHANGED]` Phase 0 decides the choices that block Phase 1; the rest are recorded in the decision log (`docs/`). The first implementation step after Phase 0 is the data model, setting assessment and CLI, followed by the process guard and the PE probe before real game inspection is connected.

#### Project name `[CLARIFIED r2]`

**Decided by Per (2026-10-31): the project name is GameSetupAdvisor.** The name says what the tool does (it advises on a game's setup) and carries no third-party name, so it avoids affiliation questions. The Linux domain is stated descriptively in the tagline and descriptions, not in the name: "GameSetupAdvisor: check and advise on game setups for Linux". Because "Linux" is not part of the name, the Linux Foundation sublicense that applies to product names containing "Linux" is not needed (see "Trademark and affiliation" below). The remote repository already exists under that name (`p1tcode/GameSetupAdvisor`, created 2026-10-31, MIT).

##### Final forms `[CLARIFIED r2]`

| Use | Form |
| --- | --- |
| Display name (README title, report header, `--version`) | `GameSetupAdvisor` |
| Internal ID (JSON `tool` field, schema `$id`), crate name | `gamesetupadvisor` |
| XDG directories (§9) | `$XDG_DATA_HOME/gamesetupadvisor/`, `$XDG_CONFIG_HOME/gamesetupadvisor/`, `$XDG_STATE_HOME/gamesetupadvisor/` |
| Binary name (full command) | `gamesetupadvisor` |
| Short binary alias | `gsadvisor` |
| Repository | `p1tcode/GameSetupAdvisor` (exists) |
| Flatpak/desktop ID, only if the tool is ever packaged (post-MVP) | `io.github.p1tcode.GameSetupAdvisor` |

One unhyphenated lowercase form is used for crate, internal ID, XDG directories and binary, so they are identical. The hyphenated `game-setup-advisor` and the underscored `game_setup_advisor` are equally free on crates.io (which treats `-` and `_` as the same name), so the crate form is only a style choice. The internal ID is fixed before any data is written (Phase 0, §9).

##### Binary alias `[CLARIFIED r2]`

Decided by Per: the short binary alias is **`gsadvisor`** and the full binary stays `gamesetupadvisor`. The alias is short (9 characters instead of 16), spells out the initials of Game Setup Advisor, and is free in every package source checked (see the collision check). Both names run the same program and are used in documentation as shown below. Only the installation mechanism is open: a second `[[bin]]` target with the same entry point (which `cargo install` installs automatically) or a packaging symlink (see "Still open"). How it reads as commands (illustrative; the subcommand names are not decided):

```text
gamesetupadvisor check <game>
gsadvisor check <game>
gsadvisor check <game> --json
gsadvisor snapshot <game>
```

##### Collision check (2026-10-31)

| Form | Result |
| --- | --- |
| `gamesetupadvisor`, `game-setup-advisor`, `game_setup_advisor` | crates.io free (both separator variants); no GitHub user or organization with these names; the only GitHub repository is Per's own `p1tcode/GameSetupAdvisor`, and a free-text search for "game setup advisor" returns one unrelated repository (an e-commerce agent project); no tool or site with this name found in web search; not in Arch repos, AUR or Repology; Flathub has no app with this name (fuzzy search returns only unrelated apps); PyPI and npm free; no Debian package ships a file with this name (exact file-name search), none in Homebrew or RubyGems; not on `PATH`. |
| `gsadvisor` (decided alias) | crates.io, PyPI and npm free; not in Arch repos, AUR or Repology; no Debian file, Homebrew formula or RubyGems gem; not on `PATH`. A GitHub user named `gsadvisor` exists (created 2020, one unrelated repository) and two unrelated `gsadvisory-*` repositories; none of this affects a binary name. |
| `gsa` | Rejected: Debian ships a file `/usr/bin/gsa`, AUR has a `gsa` package, the name is taken on crates.io, PyPI, npm and RubyGems, and a GitHub user exists. |
| `gsadv` | Rejected: free in package sources, but a GitHub user exists and the name is cryptic. |
| `gsetup` | Rejected: free in package sources, but it reads as a generic installer, is close to `gsettings`, and unrelated repositories use it (for example `gsetupmod`, 124 stars). |

Method: exact-name checks against the crates.io API, GitHub user/org lookup and repository search, AUR, Arch package search, Repology (which covers many distributions), PyPI, npm, a Flathub search (fuzzy matches only), Debian file-name search, Homebrew, RubyGems, `PATH` on the development machine, and a web search for existing tools or sites. The GitHub repository-name search (`in:name`) returned nothing even for Per's own repository (the search index lags), so the free-text GitHub search and the web search carry the weight there. The AUR search is substring-based, and no Arch files database was available, so a binary shipped under another package name is not visible there. This is not a trademark search; repeat the check just before the first publish.

##### Trademark and affiliation `[CLARIFIED r2]`

Based on the Linux Foundation pages "Sublicense the Linux Mark" and "Sublicense Agreement" (read 2026-10-31); this is not legal advice. The wording rules themselves are in §14.

- The Linux Foundation requires a sublicense when a trademark (1) contains the string "Linux" and (2) identifies software-related goods or services. GameSetupAdvisor does not contain "Linux", so no sublicense is needed and the earlier plan step to apply for one is dropped.
- "for Linux" in a tagline or description is a descriptive, factual use of the word (the Linux Foundation treats everyday descriptive uses as fair use), not part of the name. It stays that way only if "for Linux" is never made part of the name, crate, binary, repository name or logo.
- Names of third-party products appear only as plain descriptive text in documentation and descriptions, never in the name.
- The phrase "game setup advisor" is generic and descriptive, so the name has little trademark strength of its own and gives no protection against a similar name later. That is acceptable for an MIT project.

##### Confusion with existing tools `[CLARIFIED r2]`

- No existing project or site named GameSetupAdvisor was found in registries, GitHub or web search.
- AMD's **Game Advisor** (a feature of Radeon Software for Windows that analyzes live performance and recommends in-game graphics settings) shares the words "Game Advisor" and the idea of advice on game settings. The platform and function differ (Windows, in-game graphics presets, versus Linux launcher, runner and tool setup). Its trademark status was not checked. Do not shorten the name to "Game Advisor", and keep "setup" and "for Linux" in the tagline.
- Windows settings optimizers such as GameUP, FrameCoach and GameOptimizer are in the same "advice on game settings" category but are performance and hardware based, on Windows or the web.
- Related Linux tools that overlap in features are listed in §12 ("Related projects"); none has a similar name.
- "Advisor" sets an expectation of authoritative advice. The tagline and report keep the evidence scale and the "unclear" default (§3) visible.

##### Considered and set aside

- **LinuxGameAdvisor** (Per's lead earlier on 2026-10-31): clean on every checked registry, but "Linux" would be part of the product name, which the Linux Foundation treats as needing a free sublicense plus an attribution legend.
- **ProtonGameAdvisor**: technically free, but leading with "Proton" names Valve's compatibility tool and reads as an official tool, and it ties the name to one runner although the tool is launcher-independent (§1).
- **TuxGameAdvisor**, **LinuxGameCheck**: close fallbacks that were not needed.
- **First shortlist** (`gamelint`, `compatlens`, `launchvet`, `gamevet`, `compatvet`, `tweaklint`, `setuplens`): free on the checked registries, but the names did not make the Linux gaming domain obvious.

## 14. Privacy, secrets, license and name wording `[NEW]`

Launcher and game configuration contain data that does not belong in reports that can be shared. Observed or known examples: API key fields in the Faugus configuration (`steamgriddb-api-key`), account tokens in launchers with store logins (Heroic), Steam user IDs, usernames and home paths in all path fields, and local host names in system information.

- Adapters read according to an **allowlist** of fields; unknown fields are never copied into the model.
- The model has dedicated types for sensitive values that cannot be serialized without redaction; `Debug` and log output mask them.
- Paths are normalized (`~`, `$XDG_*`, library root) in reports and snapshots, and account identifiers are hashed or omitted.
- `[PROPOSAL]` Reports and snapshots have a sharing mode (redacted export is the default); the name of the CLI option for it is not chosen.
- Fixtures from the development machine are anonymized before being checked in, and a test searches all fixtures and example reports for known secrets and home paths.
- The tool does not read browser, keyring or account files outside the documented adapter fields.
- `[NEW r2]` Process-derived data stays minimal. The process guard uses command lines only for in-memory matching; reports contain at most the normalized identifier that matched (for example a game executable path), never a full command line, because command lines can carry tokens. If `environ` is ever added to the allowlist (§8), its values are never stored, logged or serialized.
- `[NEW r2]` Unprivileged by default: the program does not read other users' data and never asks for elevated access to reach secrets. If an elevated capability is ever added, the disclosure and consent rules in §8 apply; the disclosure names what will be touched, a privileged helper action never reads or persists secrets, and the action and its outcome are recorded in the report.
- `[CHANGED r2]` **License and terms:** The project is licensed under **MIT only** (not dual-licensed). The `LICENSE` file (the remote repository already has an MIT one) and `license = "MIT"` in `Cargo.toml` are in place after Phase 0. Consequences: (1) code from GPL/copyleft projects is never copied or closely translated; it is read only to understand formats (§6); (2) dependencies are limited to permissive licenses by a `cargo deny` allow-list (§4); (3) contributions are accepted under the same MIT license (inbound = outbound); (4) `[PROPOSAL]` knowledge data in `data/` is released under the same MIT license and therefore contains only facts and references, never text copied from third-party sources (§6). Source terms and copyleft considerations are described in §6.
- `[CLARIFIED r2]` **Name, wording and affiliation:** The project name is GameSetupAdvisor (§13); "Linux" is not part of it, so no Linux Foundation sublicense is needed. These rules apply to the README, the repository and crate descriptions, `--help` and `--version` text, docs and any website:
  1. "for Linux" is descriptive only. It may appear in prose, in the tagline ("GameSetupAdvisor: check and advise on game setups for Linux") and in descriptions. It is never part of the name, crate, binary, repository name, XDG directory, JSON `tool` value or logo, and "GameSetupAdvisor for Linux" is not used as a brand name.
  2. Third-party names (Valve, Steam, Proton, Wine, Lutris, Heroic Games Launcher, Faugus Launcher, GOverlay and others) appear only as plain text that says what the tool reads or supports. They are not part of the name, crate, binary or logo, their logos are not used, and no wording claims certification, endorsement or a "verified" or "compatible" badge.
  3. Non-affiliation disclaimer in the README and in the long `--version` output: "GameSetupAdvisor is an independent project. It is not affiliated with, endorsed by or sponsored by Valve (Steam, Proton), the Wine project, Lutris, Heroic Games Launcher, Faugus Launcher, GOverlay, Linus Torvalds or the Linux Foundation. Product names are used only to describe what the tool reads and supports and belong to their owners."
  4. Linux trademark attribution: wherever the word "Linux" is used in text (README, docs, website), the first prominent use is written "Linux®" and the page ends with "Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries." `[PROPOSAL]` Very short descriptions (the repository and crate description lines and the tagline) link to the README, which carries the line.
  5. GameSetupAdvisor itself carries no ™ or ®, and no trademark registration is planned. The Tux image has its own terms (Larry Ewing) and is not used without checking them.
  6. `[NEW r2]` `[PROPOSAL]` Positioning: GameSetupAdvisor is described as read-only, per-game setup advice for Linux, meaning whether a specific game's launcher, runner, component and settings combination is right, with sources and visible uncertainty. It is not described as a system health check, benchmark, optimizer, tuner or automatic fixer, and the README and descriptions make no score or performance promise (§2, §3). Suggested description wording: "Read-only, per-game setup advisor for Linux: checks a game's launcher, runner and settings against sourced rules and recommends manual changes." Whole-system diagnostics are outside the scope of the tool; the system profile (§5) is only an input to the per-game rules (§12 lists GameDoc, a tool with the broader scope).
  7. Before the first release the README, repository description, crate description and `--help` text are read against rules 1 to 6.

## 15. Risk register `[NEW]`

| Risk | Consequence | Mitigation |
| --- | --- | --- |
| Large scope (four adapters, guard, PE, history) | The MVP drags on; weak coverage | Phase 0, cut line in Phase 3, one adapter finished before the next, coverage overview |
| Format changes in launchers | Wrong reading | Version matrix, "unclear" for an unknown version, fixtures per version, pinned sources |
| Race in the process guard | Inspection can overlap with startup | Contract and measured latency (§8), documented limitations, no anti-cheat guarantee |
| False recommendations | The user takes the wrong action | Evidence scale, "unclear" as default, no FPS promises, draft rules are not used |
| Outdated knowledge | Old rules give wrong answers | Knowledge version in the report, date checked, version-scoped rules |
| Untrusted PE files | Crash, hang, resource use | Worker process, limits, fuzzing, parser probe |
| Leakage of secrets | Privacy | §14 |
| License and terms violations | Legal risk | §6 and §14 (MIT only; no copied copyleft code; permissive dependencies) |
| Developer bias (one machine: CachyOS, KDE, NVIDIA) | The core only works locally | Synthetic fixtures for AMD/Intel and other distributions; no NVIDIA assumption |
| The Space Marine 2 incident cannot be reproduced | Weak rule basis | Regression scenario as a fixture, not as a rule (§1) |
| Writing side effects when reading | Violation of "no changes" | Safe reading (§7) and write-boundary test (§11) |
| Mismatch between plan and reality | Wrong assumptions about versions and fixtures | The plan and version pins are checked against the installed state at the end of each phase |
| `[NEW r2]` A detection mechanism needs privileges | The core stops working unprivileged, or users are pushed to run as root | Polling of `/proc` is the unprivileged baseline and fallback; elevation is opt-in with disclosure and graceful degradation (§8); the no-root criterion is tested in CI (§11) |
| `[NEW r2]` Unreadable same-user processes (for example non-dumpable) | Over-blocking, or a missed detection | Behavior table in §8: classify from world-readable signals, record partial insight, block only when basic identity is unreadable |
| `[NEW r2]` Level-1 blocking reduces usability | The user cannot check settings while playing | Level 0 stays available for stored snapshots; the single policy value allows loosening later without a breaking change (§8) |
| `[CLARIFIED r2]` GameSetupAdvisor collides with another project or mark after the check | Rename, or a migration of stored data | Final forms were checked on 2026-10-31 (§13); re-run just before the first publish; the internal ID is fixed before any data is written (§9). The name is generic and descriptive, and AMD's "Game Advisor" shares words (different platform and function) |
| `[CLARIFIED r2]` README or descriptions imply affiliation or misuse a third-party mark (Linux, Valve/Steam/Proton, Wine, launchers) | Confusion, a takedown request, or a forced rename | No third-party names in the name, crate, binary or logo; "for Linux" is descriptive only; non-affiliation disclaimer and Linux attribution line; wording check before the first release (§14) |
