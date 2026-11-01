## Phase 1 — original manual-input scope and declarations
- source: docs/phase1.md
- type: nfr
- content:
  DATA_pc1b4MbH_START
  This document records the original manual-input core. A registration binds a
  user-chosen game/profile identity to an explicitly supplied game directory,
  launch options and typed declarations; `check` assesses those saved inputs.

  Phase 1 implements analysis level 0: pure assessment of explicitly supplied facts
  stored in application-owned configuration. No game path is statted, canonicalized,
  opened or executed. No launcher configuration, process list, logs, hardware data,
  network service or subprocess is consulted. A game may be running during this
  stored-input assessment; this is not a process-guard clearance for file inspection.

  Game and profile IDs are non-sensitive, user-chosen labels: 1–64 lowercase ASCII
  letters/digits, underscores or hyphens, starting with a letter/digit. A profile
  defaults to `default`. Multiple named profiles use independent registrations.
  `list` enumerates saved identities; it does not validate or assess their contents.

  Omitted declarations remain unknown. These are **manual assertions**, not detected
  facts. A generic Reflex label alone does not establish the fork's required marker
  contract. External frame-generation implementations are currently opaque and
  cannot satisfy variant-scoped rules. There is no declaration for observed runtime
  use; that field stays unknown until a future historical-log collector exists.
  DATA_pc1b4MbH_END

## Phase 1 — manual launch grammar and precedence
- source: docs/phase1.md
- type: protocol
- content:
  DATA_X4HXMwzk_START
  Supported grammar: zero or more literal `NAME=value` assignments, separated by
  spaces/tabs, followed by exactly one `%command%`. Empty launch options are allowed.
  Quotes/escapes are accepted in assignment values, not in names or the assignment
  equals sign. Quoting an entire `NAME=value` word is not an environment assignment.
  Single/double quotes and literal backslash escaping follow the documented subset
  implemented in `src/launch.rs`. Quotes concatenate within a word. Single quotes
  make `$` literal; variable expansion and command substitution are never evaluated.

  Wrappers, executable commands, scripts, `source`, redirection, pipelines, shell
  operators, globbing, expansion, unmatched quotes, newlines and arguments after
  `%command%` yield `unsupported_launch_syntax`. Such input cannot produce an
  effective configured value or recommendation. No command is ever executed.

  1. Repeated `--env KEY=VALUE` arguments describe the inherited environment; the
     last occurrence wins. The application's own gaming environment is never read.
  2. Literal assignments in launch options override this inherited layer, last wins.
  3. Reviewed, exactly version-scoped rules can resolve the known compatibility flags
     from `STEAM_COMPAT_CONFIG`; explicit environment overrides take precedence.
     Source-derived compatibility resolution stays disabled for draft rules.

  Allowlisted fields: `PROTON_USE_WINED3D`, `PROTON_VKD3D_LOWLATENCY`,
  `VKD3D_LOW_LATENCY_OFFSET`, `STEAM_COMPAT_CONFIG`. Toggles currently accept only
  literal `0`/`1`; other values are unknown, even where a particular upstream accepts
  additional spellings. Offsets parse as signed 32-bit integers; the source-scoped
  rule checks the 0–500 range. Compatibility parsing accepts only `wined3d` and
  `vkd3dlowlatency`, comma-separated. Unknown fields are discarded with a coverage
  diagnostic; unknown values become typed `unknown`. No raw unknown value is retained.
  Total launch/environment input is limited to 8 KiB. Any diagnostic prevents a
  reviewed rule from giving advice; syntactically extracted facts remain inspectable.

  An omitted setting is **unspecified**, never silently `false`. In particular,
  Steam's automatic configuration is not inferred from a missing environment variable.
  DATA_X4HXMwzk_END

## Phase 1 — registration storage and redaction
- source: docs/phase1.md
- type: nfr
- content:
  DATA_ScrF4EgK_START
  Registrations are private application configuration, separate from shareable
  reports: `$XDG_CONFIG_HOME/gamesetupadvisor/registrations/<game>.<profile>.json`.
  `HOME/.config` is used when `XDG_CONFIG_HOME` is absent/empty. A relative XDG base
  is rejected. New directories use mode 0700 and files 0600, subject to the user's
  umask. Existing registrations are create-only; choose a new profile for changed
  inputs. No automatic cleanup, mutation or snapshot history is implemented here.

  The local envelope retains the explicitly supplied absolute game path, typed facts
  and provenance. The original command, unknown environment keys/values and unknown
  version labels are not persisted. `PrivatePath` masks `Debug` and serialization;
  only the storage module can access its raw value. Paths in reports are `$GAME`.
  Labels/revisions use validated representations. Syntax/JSON errors never echo
  offending input. Users should choose non-sensitive game/profile IDs.

  Storage opens application-owned descendants relative to directory descriptors,
  rejecting symlink directories/files. The explicitly chosen XDG base may itself be
  a symlink. Reads are bounded to 64 KiB and require a regular file; FIFOs do not
  block the CLI. IDs cannot escape the registry. Unsupported schemas, corrupt data,
  wrong fact types and invented runtime observations fail explicitly. This storage
  boundary does not authorize reads of game/launcher areas.
  DATA_ScrF4EgK_END

## Phase 1 — deterministic report compatibility
- source: docs/phase1.md
- type: schema
- content:
  DATA_CqstRh70_START
  `schemas/report-v1.json` is JSON Schema draft 2020-12. Its `$id` is an identifier,
  not a runtime lookup; `schema` prints it locally. `schema_version` is the enum
  `v1`; breaking field/type/meaning changes require a new schema version. Unknown
  versions and fields are rejected. The local registration envelope has its own
  `v1` discriminator and is not an importable report or snapshot.

  Reports contain stable IDs/enums and typed values rather than English assessment
  prose. English rendering is in `src/reports.rs`. Included, configured and historical
  facts have distinct `kind` values, origins and explicit null unknowns. Reports
  include coverage, the stored-facts policy, rule/source versions, human review
  records (when present), tool version, and the SHA-256 of the bundled catalog bytes.
  No timestamps, host names or user IDs enter the deterministic assessment. Maps use
  ordered keys; catalog/source/setting arrays have a fixed order. Identical facts and
  catalog/tool versions produce byte-identical reports.

  Reports use stdout; errors use stderr. A partial report is valid JSON, not an
  internal failure. `scripts/dev.sh` forwards the application's exit code.
  DATA_CqstRh70_END

## Phase 1 — human-review gate, not hypothetical test approval
- source: docs/phase1.md
- type: protocol
- content:
  DATA_lzEo3n2m_START
  The built-in TOML catalog has three settings, all draft. No CLI flag, registration
  field or external catalog file can promote a draft. Source URLs/revisions are
  shown so the evidence can be reviewed. Candidate evaluation covers selection,
  explicit-override precedence, required component/API/integration facts, exact
  fork revisions, GPU prerequisites, frame-generation scope, and offset range/defaults.
  The pinned fork's Intel restriction is represented explicitly; missing/other GPU
  vendors stay unclear. NVIDIA and AMD paths both have synthetic tests. No rule claims
  observed use, general compatibility, an optimal value or an FPS improvement.

  Before promotion, a human must review the pinned locations in `docs/sources.md`,
  record reviewer/date and the source-ID-to-revision mapping in the rule's review
  metadata, and explicitly list
  the frame-generation variants covered by any combination claim. A general
  "frame generation unsupported" statement is not approval for every implementation.
  Rules require the matching family and exact source revision; a recognized display
  version or floating alias alone is insufficient. Updating source metadata must
  invalidate/revisit its review and bump the knowledge version; rule logic changes
  also increment the corresponding rule version.

  The Space Marine 2-inspired fixtures exercise **hypothetical** reviewed rules only
  inside unit tests. The production catalog stays draft. Unknown component revisions,
  unknown variants, external variants outside the hypothetical scope, absent files
  and incomplete integration must never become a confident conflict recommendation.

  Phase 1 engineering is implemented; its source-verified recommendation milestone
  remains pending human review. Process inspection and adapters remain Phase 2/3 work.
  DATA_lzEo3n2m_END

## Phase 1 — original host-interface boundary
- source: docs/phase1.md
- type: api-contract
- content:
  DATA_FD3lXdeN_START
  The host-collection interface is deferred until its first consumer in Phase 2;
  its contract is read-only bounded file reads, metadata and directory enumeration
  under a guard-issued permit, returning typed diagnostics. Environment/executable
  lookup is separately allowlisted. No shell, network, write method or generic
  subprocess capability is part of that interface. A fixture implementation must
  exercise the same collectors. Application-owned registration writes remain a
  separate boundary. This avoids pretending that a read-only trait alone prevents
  side effects from external commands.
  DATA_FD3lXdeN_END

## Phase 2 — implemented explicit inspection interface
- source: docs/phase2.md
- type: api-contract
- content:
  DATA_oqnqRirO_START
  Implemented: 2026-10-31. The [guard contract](process-guard.md) was written before
  implementation. Phase 1 registrations and report schema remain readable and
  unchanged; `check` continues to evaluate only stored facts.

  `GAME` is the registered game ID; `--profile` selects a named registration
  (default: `default`). The selected profile supplies the saved game directory to
  `inspect`; its manual launch settings and feature declarations are assessed by
  `check` separately. Inspection does not update either profile or assessment.

  Choose 1..32 relative files. The registered absolute root and every selected path
  component must be physical (no symlinks). Parent traversal, dot components, special
  files and files over 1 GiB are refused. Parsing uses a bounded 64 MiB cache and
  hashing uses a 64 KiB buffer; see [large-file handling](large-pe.md). There is no
  directory search. Each public
  file slot is the one-based selection order (`$GAME/<file-N>` in text); filenames
  and private paths are absent from JSON. Collection does not save snapshots.
  DATA_oqnqRirO_END

## Phase 2 — static evidence envelope and result semantics
- source: docs/phase2.md
- type: schema
- content:
  DATA_kuYdbOOl_START
  The `static_inspection` / `v1` envelope has its own checked-in schema. It records
  guard transitions/timings, the level-1 `block` policy, completed file identities,
  SHA-256, typed included evidence, file issues and coverage gaps. Runtime/configured
  use and component identity are always unknown. Numeric version resources are
  untrusted declarations, not proof of provenance or a known component revision.

  Normal import/export iteration is capped at 16,384 entries per table. Resource
  traversal is capped at 256 entries and three levels; only fixed version data with
  the documented key, binary length and signature is decoded. Unknown library and
  symbol names are discarded. Delay imports and dynamic loads are not inspected.
  Malformed/unsupported input produces an explicit per-file issue; it never proves
  feature absence. Files changed or replaced during collection lose their evidence.

  Exit 3 is expected even after successful file collection: the report has limited
  coverage. Exit 4 means preflight blocked; exit 5 means monitoring aborted. Exit 2
  means invalid input/registration; exit 1 means an internal/output failure. Worker
  failures are per-file partial results. Completed earlier selections can survive
  in an aborted report with their own identity and evidence.
  DATA_kuYdbOOl_END

## Phase 2 — process-visibility and isolation limitations
- source: docs/phase2.md
- type: nfr
- content:
  DATA_73pP7ivr_START
  Polling is a bounded observation mechanism, not a zero-overlap guarantee. The
  current target is 100 ms between scans, a 250 ms stale-heartbeat threshold and
  10 ms worker supervision checks. Slow kernel I/O or scheduler starvation can
  exceed operational bounds. The report includes maximum scan duration. Synthetic
  timings do not establish real Steam/Faugus/Lutris/Heroic startup coverage.

  The guard cannot attribute an unobserved short-lived game, a detached lingering
  wineserver, hidden namespace activity or a Wine executable named only through an
  unmapped C: drive. Native executable containment, exact absolute/Wine Z: arguments
  and relative EXE arguments with readable cwd are the implemented signals. Wine
  arguments requiring symlink resolution or parent traversal are not resolved by
  preflight; they need launcher-specific identity support. Launcher
  early-start identifiers and installation/version-specific tests belong to Phase 3.
  The cgroup is read only for the visibility contract; no launcher-specific cgroup
  attribution rule is enabled. All game reports disclose unverified launcher chains.

  The worker receives a read-only descriptor, uses no executable mapping, has a
  cleared environment, `no_new_privs`, parent-death termination, resource limits and
  bounded output/time. This is process/resource isolation, not a complete syscall
  sandbox. Landlock/seccomp were evaluated as additional defense, but are deferred:
  they need a separately tested kernel/runtime support policy. No privilege escalation,
  hooking, injection, automatic settings changes or performance benchmarking is added.
  DATA_73pP7ivr_END

## Guard — admission states and fail-closed visibility
- source: docs/process-guard.md
- type: protocol
- content:
  DATA_9gAWh6m5_START
  This contract is written before the Phase 2 implementation. Its tests use synthetic
  processes and PE files; real launcher-chain coverage remains separately declared.

  `inspect GAME --file relative/path.exe` is an explicit level-2 operation. It loads
  only the tool's own registration before preflight. `check` remains level 0. The
  same guard admission API covers level 1 with `level1_while_running = block`.

  States: `Ready → Preflight → Monitoring → Inspecting → Completed | Aborted |
  Blocked | Failed`. Every transition is included in a separate versioned inspection
  envelope; Phase 1's report/schema and existing registrations retain compatibility.

  Preflight requires a non-root real/effective UID, visible self and parent, an init
  process at PID 1, no known container/sandbox markers, and readable same-user basic
  process metadata. This is a conservative host-visibility heuristic, not proof that
  every namespace or concealment mechanism is detectable. Unknown visibility blocks.
  DATA_9gAWh6m5_END

## Guard — private process identity and target evidence
- source: docs/process-guard.md
- type: nfr
- content:
  DATA_lKQQEMrm_START
  Only `/proc/<pid>/{status,stat,cmdline,cgroup}` and `exe`/`cwd` symlinks are used.
  `status` supplies the real UID before other per-process reads. PID 1 and the parent
  have the minimum identity reads needed for preflight. No environment, mappings,
  open-file table, process memory or privileged mechanism is inspected.

  Process identity is `(PID, start_time)`, checked before/after collection. Exited or
  reused processes are retried on a later scan. Zombies and kernel threads are ignored.
  Unreadable basic metadata blocks; denied `exe`/`cwd` leaves explicitly partial
  insight and classification uses the remaining signals. No command line, process
  ID, cgroup value or host path is serialized into reports.

  Target evidence is a native executable under the registered root, or an exact
  absolute/Wine Z-drive executable argument under that root, or a relative executable
  argument rooted by the process's working directory. Launcher clients, inspection
  workers and the inspector itself are excluded as target seeds. A launcher client's
  shared ancestry alone never makes it a target. Matched processes and their
  descendants are tracked by PID/start-time; unrelated processes do not block.
  This does not claim verified Steam/Faugus/Lutris/Heroic early-start signals.
  DATA_lKQQEMrm_END

## Guard — synchronized opens and cancellation
- source: docs/process-guard.md
- type: protocol
- content:
  DATA_pcmA7UkT_START
  Before any game-area open, the monitor performs a fresh second scan. All opens
  are admitted through one synchronized guard permit. Publishing an abort and
  admitting file jobs are serialized. Once abort is published, no new guarded open
  is admitted. Previously admitted operations can be in flight. No new worker opens
  an inspected path: the supervisor passes one already-open read-only descriptor.

  The initial poll target is 100 ms. A scan/heartbeat older than 250 ms invalidates
  admission; the supervisor checks every 10 ms while a worker runs. A detected start,
  lost insight or stale monitoring aborts active inspection. The worker's process
  group is killed and reaped, targeting termination within 1 s of detection. These
  are measured operational bounds, not real-time guarantees under arbitrary kernel
  I/O stalls, suspension or scheduler starvation.
  DATA_pcmA7UkT_END

## Guard — bounded observation and worker resources
- source: docs/process-guard.md
- type: nfr
- content:
  DATA_zkz74rDw_START
  Each procfs field is capped at 64 KiB; scans stop at 16,384 directory entries,
  1,024 command-line fields per process, 16 MiB total retained argument bytes or
  the stale-scan threshold. Exceeding a bound blocks/aborts rather than treating a
  truncated observation as complete. Descendant traversal uses a bounded queue.

  Each worker handles one file, with a 5 s wall timeout, 2 s CPU limit, 512 MiB
  address-space limit, zero core/file-output allowance and a bounded stdout protocol.
  The child sets a parent-death kill signal and checks its expected parent identity
  before reading. The parent re-executes only its own binary, never a game executable.
  Worker protocol and parent identity are checked before parser output is accepted.

  PE32/PE32+ structure, recognized imports/exports and fixed numeric version resources
  are data only. Imports indicate included API references; they do not establish a
  configured API, active use, low-latency integration or component fork/revision.
  Unknown/malformed/unsupported information remains explicit. No inspected library
  is loaded, executed or mapped with executable permissions.

  File slots identify the order of explicit `--file` arguments. Public paths are
  `$GAME/<file-N>`; arbitrary filenames, import/export strings and version-resource
  strings are not copied to reports. Only an enumerated symbol/library vocabulary
  and numeric metadata are exported. JSON stdout is separate from diagnostics.
  DATA_zkz74rDw_END

## Large-PE follow-up — bounded hashing, parsing and identity
- source: docs/large-pe.md
- type: nfr
- content:
  DATA_gF3iPgFm_START
  The initial 64 MiB **whole-file** limit is replaced with a 1 GiB admission ceiling
  and bounded-memory I/O. `inspect` keeps the same command, JSON schema and evidence
  semantics. EXEs and DLLs use the same path. Automatic discovery/assessment remains
  Phase 3 work.

  - The supervisor still opens one selected file read-only under the process guard
    and passes its descriptor to a re-executed worker. Workers do not open game paths.
  - Each full SHA-256 pass reads exactly the admitted file length, then one extra
    byte to detect growth. A 64 KiB buffer includes every byte, including overlays,
    certificates and padding. A short read or unexpected extra byte invalidates it.
  - Parsing between the two hashes uses `object 0.40.0`'s `ReadRef`/`ReadCache`,
    wrapped with pre-allocation bounds: 64 MiB total unique `(offset, size)` cache
    payload, 4,096 read requests including cache hits, and 4 KiB delimited strings.
    Overlapping ranges count separately; identical ranges share cached bytes.
  - Maximum successful file I/O is twice the admitted length plus 64 MiB of parser
    reads and two end-of-file probes. At the ceiling this is 2 GiB + 64 MiB + 2 bytes.
    Cache bookkeeping is also bounded by the request count. Neither hashing nor
    parsing creates a whole-file buffer or maps the file.
  - Existing import/export (16,384 entries each), resource (256 entries, depth 3),
    worker address-space (512 MiB), CPU (2 s), wall (5 s), output (64 KiB), and
    startup-cancellation bounds remain in force.
  - PE readers sometimes request an entire data section. A file with a needed
    section larger than the cache, or too many overlapping sections/resources,
    returns `parser_limit`. This is not unlimited-layout support. Slow storage or
    hashing can still hit worker time/CPU bounds before reaching the size ceiling.
  - Cache exhaustion or an I/O error remains a failure even when the upstream
    parser tolerates an optional COFF/name-table decoding error.
  - Normal import descriptors, thunks and names are read by their individual RVAs
    (relative virtual addresses), each mapped through the section table. Different
    DLL names and lookup tables may reside in different sections. The decoder uses
    object's typed PE records, supports ordinal imports and falls back to the import
    address table when the original lookup table is absent. Missing terminators,
    invalid RVAs and PE32+ reserved name-address bits are rejected within the budgets.
  - Device/inode/size/mtime/ctime and both complete digests must agree; the supervisor
    rechecks the selected directory entry. These checks detect observed changes,
    not an atomic snapshot of a concurrently modified filesystem.
  DATA_gF3iPgFm_END

## Large-PE follow-up — normal-import correction and regression scope
- source: docs/large-pe.md
- type: protocol
- content:
  DATA_x5dnhh9y_START
  Generated PE32 and PE32+ data exercise metadata moved beyond the old 64 MiB
  boundary, large sparse overlays, full-file hashes, the exact 1 GiB boundary and
  one byte above it. No proprietary binary is stored in fixtures.

  Reader tests cover overflowing/out-of-range offsets, refusal before allocation or
  I/O, overlapping-cache accounting, repeated-read exhaustion, string boundaries,
  truncation and ignored optional-table errors. The existing truncation/mutation
  corpus and fuzz entry now traverse this same bounded reader.
  Synthetic PE32/PE32+ import tests also cover names split across sections, IAT
  fallback, ordinal zero, reserved name-address bits, a missing name terminator at
  a section boundary, and exclusion of the delay-import directory.

  The old convenience import iterator also visited delay imports despite the
  reported normal-import-only coverage. The new decoder explicitly visits only the
  normal directory. Counts can therefore differ from earlier builds; delayed imports
  remain an explicit coverage gap rather than silently contributing evidence.
  DATA_x5dnhh9y_END

## Phase 3 — implemented automatic workflow and discovery exception
- source: docs/phase3.md
- type: protocol
- content:
  DATA_jFZYRUgT_START
  Implemented 2026-10-31 within the scope below. Normal workflow: `discover` → `analyze GAME` → one
  assessment. Manual registration remains an optional fallback; missing facts are
  coverage gaps, never required form fields.

  On 2026-10-31 the user approved reading launcher **identity/index metadata** before
  a target is selected, including while games run. Discovery projects game IDs,
  display names and installation/executable paths only. Mixed index/config files
  are necessarily read as bytes but their settings are discarded during discovery.
  Steam appinfo application types distinguish support tools from selectable games;
  exact known support IDs provide a fallback when type metadata is missing. Support
  tools have their own report list. Lutris records without a title use a labelled
  fallback only for validated name-and-ten-digit-timestamp filenames.
  No account credential files are read. Discovery does not inspect game binaries.

  After selection, a single target guard covers configuration reads, system
  collection, automatic binary selection and worker inspection. Settings are read
  again under that guard. Discovery is not proof that the game is stopped. Unknown
  process visibility blocks collection; detected startup aborts further work.
  DATA_jFZYRUgT_END

## Phase 3 — integration policy and manual fallback interface
- source: docs/phase3.md
- type: api-contract
- content:
  DATA_Wje0EBUf_START
  Add `--json` for structured output. The schemas are `schema --discovery` and
  `schema --automatic`. `register`/`list`/`check`/`inspect` retain their manual
  semantics. Discovery includes saved registrations; automatic analysis uses their
  paths, not their saved declarations. Personal profiles remain independent.

  `integrations` lists all eight launcher/type combinations. For example,
  `integrations steam-flatpak disabled` disables that instance. `enabled` reports a
  missing root; `auto` quietly skips one. Policies are a strict map stored in
  `$XDG_CONFIG_HOME/gamesetupadvisor/integrations.json` (default `~/.config`). A
  private mode-0600 temporary file, exclusive update lock, sync and atomic rename
  avoid partial updates. Application-owned directory symlinks are refused; the
  directory must be mode 0700. A crash can leave a lock; no stale lock is silently
  removed. Policy changes never rewrite registrations or launcher configuration.
  DATA_Wje0EBUf_END

## Phase 3 — researched adapter formats and collection limits
- source: docs/phase3.md
- type: schema
- content:
  DATA_YFw7clnU_START
  Version numbers below identify researched formats, **not detected launcher builds**.
  Installed launcher build remains unknown. Unsupported explicit versions and
  ambiguous sources are gaps, never guessed upgrades to coverage.

  | Adapter | Discovery | Guarded configuration |
  | --- | --- | --- |
  | Steam, native/Flatpak | KeyValues1 `libraryfolders.vdf`, `appmanifest_*.acf`; numeric ID/build, title and install directory; appinfo v28/v29 type metadata | Account-consensus launch options, bounded literal wrapper chains, per-game/Deck/app/global/legacy/stable compatibility choice, custom descriptors and built-in aliases across libraries |
  | Faugus 2.5.4/2.5.5, native/Flatpak | `games.json` IDs, titles and absolute executable paths | Global `envar.json` assignment array, overridden by literal game `launch_arguments`; game runner `Default` refers to global selection; explicit absolute runner or the pinned system CachyOS SLR location; prefix and MangoHud/GameMode declarations |
  | Lutris 0.5.22, native/Flatpak | Installed `pga.db` library rows link names/config IDs to `games/*.yml`; YAML supplies executable/working directory | Revalidated library membership, then mapping-only YAML; `system.env` per-key merge system → runner → game for Wine/Linux records; explicit prefix/custom Wine path |
  | Heroic 2.22.4, native/Flatpak | Legendary/Epic `legendaryConfig/legendary/installed.json` | `config.json/defaultSettings`, then `GamesConfig/<app>.json`; absent/v0 or v0.1 game config; shallow game overrides replace `enviromentOptions` arrays; explicit prefix/runner and MangoHud/GameMode declarations |

  Not collected: account credentials or arbitrary account choice, Faugus named/floating runner
  resolution and path interpolation, Lutris runner defaults/full YAML, Heroic
  GOG/Nile/sideload and generated defaults, scripts and arbitrary wrapper semantics.
  An unsupported launch chain makes effective settings unclear, while independently
  collected launcher runner/prefix declarations remain available and source-labelled.
  Selected index identities are revalidated under the guard before configuration is
  used; identity changes discard configuration and stop dependent collection.
  DATA_YFw7clnU_END

## Phase 3 — Steam compatibility precedence and literal chains
- source: docs/phase3.md
- type: protocol
- content:
  DATA_cgCdu7np_START
  Recognized rule settings: `PROTON_USE_WINED3D`, `PROTON_VKD3D_LOWLATENCY`,
  `VKD3D_LOW_LATENCY_OFFSET`, `STEAM_COMPAT_CONFIG`. Values retain source labels and
  configuration-file hashes. Explicit absolute `WINEPREFIX`, `PROTONPATH`,
  `DXVK_CONFIG_FILE` and `MANGOHUD_CONFIGFILE` paths are private inputs when the
  literal grammar is supported. Arbitrary environment is discarded. The analyzer's
  shell environment is not substituted for the launcher's inherited environment.

  Steam compatibility precedence is explicit per-game mapping → Deck recommendation
  (when os-release establishes a Steam Deck) → app mapping → global user mapping →
  legacy mapping → stable alias. Native Linux apps without a higher-priority choice
  do not inherit a global Proton default or an assumed Proton prefix. Missing or
  malformed higher-priority evidence blocks fallback. The selected declaration and
  whether its installation was found are separate fields. Ambiguous installations
  are unresolved; an explicit `PROTONPATH` updates both the path and its provenance.

  Literal chains support assignments, `env`, GameMode, MangoHud, a small Gamescope
  option subset and quoted absolute or `./` game-relative `bgmod` paths. No shell,
  PATH search or wrapper execution is involved. The report records syntax coverage
  and wrapper order, not authenticated wrapper identity or runtime behavior.
  DATA_cgCdu7np_END

## Phase 3 — Lutris installed-library membership correction
- source: docs/phase3.md
- type: protocol
- content:
  DATA_b4PIQNer_START
  Configuration files can outlive their library entries or belong to hidden games.
  Discovery follows installed, non-hidden rows in the `games` table (`installed=1`,
  `name`, `configpath`), excluding membership in Lutris's `.hidden` category through
  `games_categories`/`categories`, instead of treating
  every YAML file as a current game. Titles come from the library; equal titles are
  not merged when they identify distinct installed configurations. Orphan YAML files
  are neither opened nor removed. Missing linked configurations are reported.

  Lutris selects the legacy XDG config directory when present, otherwise its XDG data
  directory. The default index is `data/lutris/pga.db`; literal absolute `pga_path`
  in `[lutris]` of `lutris.conf` is supported as an identity-only path projection.
  ConfigParser interpolation, quoted paths and DEFAULT inheritance are unsupported.
  Native and Flatpak roots follow the same rules.
  DATA_b4PIQNer_END

## Phase 3 — bounded read-only Lutris database copies
- source: docs/phase3.md
- type: nfr
- content:
  DATA_5mqFzUy7_START
  Database copies are at most 16 MiB. Byte/file identity is checked by the host's
  double-read boundary, with a further hash reread after projection. Visible
  `-journal`, `-wal` or `-shm` sidecars, WAL-mode headers, concurrent changes,
  unsupported schemas, generated columns and views prevent library use. SQLite is
  read-only, defensive and in-memory, with extensions disabled, zero attachments,
  1 MiB values, 64 KiB SQL and 65,536 VM-opcode limits, 128 columns, depth 32, a one-million-step
  progress budget and a one-second progress deadline. At most 4,096 installed rows
  are retained. This is a checked file copy, not live database transaction/recovery
  support. Busy or unsupported indexes produce a coverage gap rather than promoting
  orphan files. Only an absent index permits the labelled config-only fallback.
  Membership and index-path selection are checked again under the selected-game
  guard before reading game settings.
  DATA_5mqFzUy7_END

## Phase 3 — tool and optional game declarations
- source: docs/phase3.md
- type: schema
- content:
  DATA_nQZI7HPe_START
  These are separately labelled declarations. Only the supported selected GOverlay
  chain projects its allowlisted exports into configured launch facts:

  - Game-root `dxvk.conf` or explicit absolute selection: unsectioned
    `dxgi.maxFrameLatency`, `d3d9.maxFrameLatency`, `dxgi.syncInterval`,
    `dxgi.maxFrameRate` scalars.
  - GOverlay 1.9.4 `bgmod.conf` beside the configured wrapper; a wrapper in a `bgmod`
    directory uses sibling `gameconfig/global`. `[Env]` rule-setting exports require
    `GOVERLAY_TWEAKS=1`; `MANGOHUD_CONFIGFILE` is read regardless of that gate. The
    upstream always-exported `DXIL_SPIRV_CONFIG` is outside our value allowlist.
    Nested literal `env` assignments override earlier wrapper exports. Unrelated
    wrapper controls/unknown variables are discarded. A game-root file without a
    selected wrapper remains only a separate file declaration. Wrapper self-updates,
    executable replacement, dynamic game detection and installed build are unknown.
  - Explicit MangoHud configuration: `fps_limit`, `vsync`, `gl_vsync` scalar
    declarations; automatic global/per-executable search is not implemented.
  - Small Unreal GameUserSettings subset: `Config/DefaultGameUserSettings.ini` and
    `Saved/Config/{Windows,WindowsNoEditor,Linux}/GameUserSettings.ini`, relative to
    the installation root. Only `[/Script/Engine.GameUserSettings]` `bUseVSync` and
    integral `FrameRateLimit` (0–1000) are retained. The exact source is labelled;
    default/saved declarations are not asserted to be the active profile. Custom
    classes, configuration hierarchy, packed files and prefix AppData are unknown.
    These are optional discovery locations, not engine identification: absent files
    do not create individual coverage gaps. Unreadable, unsafe, oversized, changed,
    cancelled or malformed reads still produce gaps. General game-settings coverage
    stays unknown even when no applicable configuration is found.

  Graphics API, frame generation, Gamescope parameters and actual tool effectiveness
  are not reliably established by this scope and stay unknown.
  DATA_nQZI7HPe_END

## Phase 3 — static system evidence and original automatic binary-selection budget
- source: docs/phase3.md
- type: nfr
- content:
  DATA_rEjrls5W_START
  System collection reads PCI/sysfs display-device vendor/device/driver, a module
  version file where present, numeric kernel release, `XDG_SESSION_TYPE`, and
  `/usr/share/vulkan/icd.d` API-version declarations. No helper/library is executed.
  With multiple GPUs, the selected GPU remains unknown. Marketing names, Mesa
  package/version and runtime Vulkan device capabilities are outside coverage.

  Game search is deterministic and breadth-first: four directory levels, at most
  256 directories / approximately 8,192 entries, 20 game binaries. Executables
  and a fixed graphics/upscaler/wrapper DLL-name allowlist are candidates; imported
  libraries are not recursively followed. The selected executable is first, then
  NVAPI candidates, other executables and D3D12/other allowlisted components.
  Prefix `system32`/`syswow64` and known Proton DXVK/VKD3D/NVAPI component directories
  contribute at most six binaries per area. Candidates from both architectures are
  gathered before truncation, prioritizing NVAPI then D3D12. Runner coverage includes
  legacy `files/lib{,64}/wine/{dxvk,vkd3d-proton,nvapi}` and modern
  `files/lib/wine/{dxvk,vkd3d-proton,nvapi}/{i386-windows,x86_64-windows}`.
  Missing alternative layouts do not imply a wholly missing component directory
  when another layout exists. Other errors and truncation remain explicit.
  The total is at most 32. Every result has an anonymous slot, area, candidate
  role, hash, numeric version and per-file issue. A filename role is not verified
  component identity. Limits/skips are explicit.
  DATA_rEjrls5W_END

## Phase 3 — automatic v2 envelope
- source: docs/phase3.md
- type: schema
- content:
  DATA_0NpBrTqH_START
  Automatic reports now include offline DXVK-NVAPI identity and 0.9.3 release
  context; see [the catalog contract](catalog.md#offline-dxvk-nvapi-release-reference).
  This required section advances the automatic envelope to `schema_version: v2`
  and `schemas/automatic-v2.json`. The historical v1 schema is retained; current
  typed automatic-report readers reject v1 instead of guessing missing context.
  Discovery, stored-fact, registration and explicit-inspection formats stay at v1.
  `schema --automatic` emits the current v2 schema.
  DATA_0NpBrTqH_END

## Phase 3 — bounded configuration and binary admission
- source: docs/phase3.md
- type: nfr
- content:
  DATA_ieSk0cgQ_START
  The shared configuration boundary admits at most 8,192 operations, 2 MiB/file
  (16 MiB for Steam appinfo),
  64 MiB aggregate read bytes (including rereads), and 4,096 entries/directory.
  It checks a 60-second admission deadline. Bytes are read twice and file identity
  is rechecked; changes discard the document. Directory identity is rechecked too.
  JSON duplicate keys, excessive structure and unsupported YAML/VDF constructs
  are rejected. Directory/file descendants cannot be symlinks. Known root aliases
  are explicitly resolved, then reads are descriptor-relative and read-only.
  Appinfo v28/v29 decoding has a 2 MiB selected-record ceiling, 65,536 records/keys,
  depth 32, 262,144 nodes and 16 MiB decoded-text budget. The last bound prevents
  v29 string-table expansion from multiplying memory without limit. Only requested
  records are decoded; token/header fields are discarded. Duplicate IDs/keys,
  truncation, invalid offsets/key indices and unknown versions fail closed.

  Binary collection checks a separate 60-second admission deadline. Existing PE
  workers retain their 1 GiB file ceiling, 64 MiB demand cache, five-second wall,
  two-second CPU, 512 MiB address-space and bounded-output limits. Local filesystem
  admission deadlines do not interrupt a blocked kernel filesystem operation.
  DATA_ieSk0cgQ_END

## Catalog — current draft gate and historical starting scope
- source: docs/catalog.md
- type: protocol
- content:
  DATA_ZTDDKB4Z_START
  Status: Catalog **0.2.1** contains four **draft** rules and emits no recommendations.
  The [saved-frame-generation exclusion](space-marine-2.md) v1 was suspended after
  its game-specific applicability was challenged. Its v2 candidate adds explicit
  D3D12/game-integration prerequisites and has no active review approval.
  Metadata is in `data/settings/catalog.toml`. See `phase1.md` for historical coverage
  and `space-marine-2.md` for the evidence audit and retained artifact collection.

  ## Phase 1 starting scope

  | Stable setting ID | Input / component | Intended assessment | Required evidence |
  | --- | --- | --- | --- |
  | `proton.vkd3d_low_latency` | `PROTON_VKD3D_LOWLATENCY`, identified Proton-CachyOS build | Explain component selection and prerequisites; do not equate a requested selector with effective use | Pinned runner code, component presence, actual component identity and launch provenance |
  | `vkd3d.low_latency_offset` | `VKD3D_LOW_LATENCY_OFFSET`, identified low-latency fork | Explain separate tuning and the documented range/default; no claimed optimal value | Exact fork revision and its documentation/implementation |
  | `proton.use_wined3d` | `PROTON_USE_WINED3D`, `STEAM_COMPAT_CONFIG` | Demonstrate defaults versus explicit override with a documented renderer-selection example | Pinned Proton version and scoped configuration |

  The first combination rule candidate is the low-latency fork's documented frame
  generation limitation at revision `f4e0518cdd35fee0629e25367422bcbc17cbc122`.
  It needs a known selected component, a known configured frame-generation variant
  and evidence that the limitation covers that variant. The README's general
  wording must not be extended to every external frame-generation mechanism.
  Missing component revision, ambiguous wrapper behavior or unknown variant yields
  `unclear`, not `conflict` or `suitable`.

  Feature facts distinguish `dlss_frame_generation`, `fsr_frame_generation`,
  `external_frame_generation` (with a named implementation), and `unknown`.
  Recognizing a file or setting does not establish that it was used during a run.

  Drafts may be tested as hypothetical fixtures but cannot generate user-facing
  recommendations. Real source review records the reviewer, date, source locations
  and applicable versions before promotion to `source-verified`.
  DATA_ZTDDKB4Z_END

## Catalog — family-specific version representations
- source: docs/catalog.md
- type: schema
- content:
  DATA_ufR60a1Z_START
  Always retain the original label, detected family, channel/fork, identification
  method and an optional parsed representation. A parsed label is not proof of the
  identity of the DLL copied into a prefix.

  | Family | Recognized representation / comparison policy |
  | --- | --- |
  | Valve Proton | Numeric release plus separate branch/channel and build revision; experimental labels need a revision, not lexical ordering |
  | GE-Proton | GE release sequence within GE only; never compare directly with Valve Proton numbers |
  | Proton-CachyOS | Release tuple, build date and suffix/channel, interpreted by a documented grammar; packaged epoch/release and display aliases are separate |
  | DXVK | Upstream numeric release or an exact commit; fork identity must match |
  | DXVK-NVAPI | Exact upstream release-artifact SHA-256, size and PE architecture; custom builds and numeric version resources alone remain unidentified |
  | VKD3D | Distinct upstream/fork identities; exact commit membership for the initial low-latency rule, not guessed ordering between hashes |
  | Wine | Numeric release and stable/development/staging identity where known |
  | NVIDIA driver | Numeric driver components, separated from distribution package release |
  | Mesa | Numeric upstream release and explicit prerelease handling; vendor GPU identity is separate |
  | Unknown / floating | Store the label and reason; comparison is `unknown` |

  Use explicit comparison outcomes such as `less`, `equal`, `greater` and `unknown`.
  No universal semver parser and no `Ord` implementation that invents ordering for
  unknown or cross-family versions. Version interval endpoints must belong to the
  same family/channel. Commit-limited rules use explicit revision sets.

  Every parser grammar needs boundary and unknown-format tests when implemented.
  In Phase 1, implement only the families used by the starting catalog; keep the
  remaining representations opaque until their grammar is verified.
  DATA_ufR60a1Z_END

## Catalog — offline DXVK-NVAPI reference identity and declarations
- source: docs/catalog.md
- type: schema
- content:
  DATA_FOKpCDwK_START
  `data/components/dxvk-nvapi.toml` contains original factual metadata for upstream
  0.9.2 and 0.9.3, with 0.9.3 as the explicit reference release (not a claim about
  the latest available release). Its independent version and content SHA-256 appear
  in automatic reports. It contains no reviewed recommendation rules; the existing
  settings catalog and human-review gate continue to control recommendations.

  Five artifact fingerprints were computed from official archives after checking
  their SHA-256 against GitHub's published asset digests: x86/x64 for 0.9.2 and
  x86/x64/ARM64X for 0.9.3. ARM64X has PE machine `0xaa64` and is represented as
  `aarch64`, with the upstream `arm64x` member retained. No upstream binaries are
  distributed or executed. Matching requires a successful, unchanged PE inspection,
  exact whole-file SHA-256, size and architecture. A filename or numeric version
  resource is insufficient. This identifies artifact bytes, not reproducibility of
  the upstream build, signatures, runtime selection or safety of arbitrary binaries.

  The automatic `nvapi.copies` list retains each candidate's anonymous slot and
  game/prefix/runner area. `exact_release_artifact: null` means identity/version
  unknown (possibly a custom, repackaged, unsupported or unsuccessfully inspected
  file), never "NVAPI absent". Different identified releases are reported per copy;
  none is chosen as effective. DLL overrides, startup copies, runner rewrites and
  actual feature use remain unknown. Raw static-inspection evidence stays separate
  from this catalog-based interpretation.

  0.9.3 context includes OMM (effective VKD3D-Proton 3.1+ and
  `VK_KHR_opacity_micromap`) and layer-free Vulkan Reflex (`VK_NV_low_latency`
  revision 2, winevulkan 1.4.357+ and application enablement). NVIDIA R615+ is the
  documented driver context, not proof of device extension availability. The
  alternative Reflex layer uses `VK_NV_low_latency2`; blanket removal advice is not
  supported. All prerequisite satisfaction and runtime applicability remain unknown.
  DXVK-NVAPI forwards calls and does not itself implement DLSS, Reflex or PhysX.

  The nine collected environment keys are listed in `nvapi::is_key`: Proton
  force/disable, DXVK enable, other drivers, experimental D3D12 shader extensions,
  Vulkan Reflex enable/fake/disable and reported-driver override. Declarations use
  the existing launcher/wrapper order and GOverlay tweaks gate, with source labels.
  Only literal 0/1, empty values, and decimal reported-driver overrides in
  100..99999 are retained. Other values are unknown and omitted; the layer-disable
  key records only empty/nonempty (even `0` is nonempty). Arbitrary DRS settings,
  entry-point lists and log paths are omitted. `DXVK_NVAPI_DRIVER_VERSION` never
  becomes evidence of the actual installed driver. These are configured literals,
  not effective values, defaults or recommendations.
  DATA_FOKpCDwK_END

## History — implemented snapshot command behavior
- source: docs/history.md
- type: api-contract
- content:
  DATA_6kesd6HZ_START
  Phase 4's history slice adds immutable automatic-assessment snapshots, comparison,
  user experience marks and offline reassessment. Recommendation approval, automatic
  adaptation identification and multi-rule conflict ranking remain separate Phase 4
  work. Production rules still require human source/applicability review.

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
  DATA_6kesd6HZ_END

## History — immutable capture and comparison identity
- source: docs/history.md
- type: schema
- content:
  DATA_y7afxxhP_START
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
  DATA_y7afxxhP_END

## History — semantic comparison, experience marks and offline reassessment
- source: docs/history.md
- type: protocol
- content:
  DATA_tiaWBh0I_START
  Comparison groups differences in configuration/provenance, component inventory,
  system declarations, collection coverage, catalog/tool versions, and assessments.
  Both capture statuses are always shown. A difference in recorded setup fields is
  not proof that the actual setup changed: a formerly unavailable source can supply
  new information. Coverage and knowledge indicators provide that context rather
  than assigning an unproven cause to a changed assessment.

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
  DATA_tiaWBh0I_END

## History — private bounded storage and atomic publication
- source: docs/history.md
- type: nfr
- content:
  DATA_fUD4rTjo_START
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
  DATA_fUD4rTjo_END

## Native Linux — execution declarations and backward-compatible history
- source: docs/native-linux.md
- type: schema
- content:
  DATA_KmxyyoJ9_START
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

  `execution` is an optional extension to automatic v2 and reassessment v1.
  Earlier automatic v2 snapshots without it remain readable: absent metadata is not
  invented, and serialization omits the field so their canonical bytes/content IDs
  remain stable. Existing snapshot v1 files need no rewrite or migration.

  Comparison includes the recorded execution declaration. Scoped NVAPI context is
  an assessment difference, so a Windows/native scope change is not misreported as
  a changed catalog. Offline reassessment honors captured platform declarations;
  old snapshots with no declaration keep their unknown scope. Reading, comparing
  and reassessing history performs no new platform discovery.
  DATA_KmxyyoJ9_END

## Native Linux — platform resolution and scoped collection
- source: docs/native-linux.md
- type: protocol
- content:
  DATA_FcdhhMOE_START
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
  DATA_FcdhhMOE_END

## Native Linux — Steam argument-only launch options
- source: docs/native-linux.md
- type: protocol
- content:
  DATA_F7KZqjQM_START
  Literal options without `%command%` are appended game arguments. Even strings
  such as `PROTON_USE_WINED3D=1` or `mangohud` are arguments in this form, not collected
  environment assignments or requested wrappers. Raw argument values are discarded.

  With `%command%`, the existing bounded wrapper/environment grammar applies.
  Quoted/embedded or duplicate command placeholders, dynamic expansion and shell
  operators are unsupported. An otherwise literal template with an unrecognized
  wrapper/argument form reports `launch.unsupported_wrapper_or_arguments` separately
  from `launch.literal_syntax`. No wrapper is executed to determine its behavior.
  DATA_F7KZqjQM_END

## CS2 — automatically collected legacy launch-chain declarations
- source: docs/cs2.md
- type: protocol
- content:
  DATA_xICAuA9v_START
  The ordinary `discover` → `analyze GAME` workflow reads Steam's saved launch
  options and CS2 video settings. No manual launch string or saved profile is needed.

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
  DATA_xICAuA9v_END

## CS2 — legacy fgmod export projection
- source: docs/cs2.md
- type: schema
- content:
  DATA_XeenX1OR_START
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
  DATA_XeenX1OR_END

## CS2 — saved video format 16, not runtime proof
- source: docs/cs2.md
- type: schema
- content:
  DATA_1kn620Ek_START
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
  DATA_1kn620Ek_END

## Same-setting resolution — implemented policy v1
- source: docs/rule-resolution.md
- type: protocol
- content:
  DATA_jMVyYD66_START
  The remaining Phase 4 rule-engine slice combines evaluated rules for the **same
  setting**. It is used by saved-manual assessment, automatic assessment and offline
  snapshot reassessment. Native-Linux assessment still excludes the Windows catalog.
  Resolution is pure: it performs no collection, network access or setting changes.

  The built-in catalog contains four draft rules, including the suspended
  [saved-frame-generation candidate](space-marine-2.md).
  Conflict scenarios use explicitly hypothetical reviewed
  fixtures; they do not establish a real game compatibility claim. Cross-setting
  interactions remain the responsibility of the individual combination rules.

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
  DATA_jMVyYD66_END

## Same-setting resolution — optional metadata and immutable history
- source: docs/rule-resolution.md
- type: schema
- content:
  DATA_UUsqnbkO_START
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
  DATA_UUsqnbkO_END

## Advice preview — implemented draft visibility and publication gate
- source: docs/advice.md
- type: protocol
- content:
  DATA_pHjQHkzU_START
  This document describes the implemented preview at `b419a13`. The user subsequently
  selected a general, deterministic, LLM-free approach with declared network
  lookups; see the [design for approval](superpowers/specs/2026-11-01-deterministic-advisor-design.md).
  The candidates below remain unapproved during that redesign.

  `--preview-advice` exposes unapproved proposals for review. It performs the normal
  guarded collection and no setting changes. Ordinary assessment lists pending
  candidates without exposing proposed actions. Drafts never populate `action`;
  preview proposals live in `proposed_action`, with `status=draft` and no review.
  Blocked, aborted or failed collection suppresses both actions and proposals.

  Publication requires an explicit per-rule review record covering every referenced
  source revision. Source changes invalidate that record. No CLI flag approves a
  rule. The first reviewed set will appear in ordinary `analyze` without requiring
  manual facts or a preview flag.
  DATA_pHjQHkzU_END

## Advice preview — case matching and optional captured context
- source: docs/advice.md
- type: schema
- content:
  DATA_QrxfEROk_START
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
  DATA_QrxfEROk_END

## Advice preview — four unapproved candidate definitions
- source: docs/advice.md
- type: schema
- content:
  DATA_8xbJJgTh_START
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

  This preview does not claim complete Proton-variable coverage. The expanded
  declaration allowlist supplies inputs for upcoming rules, not automatic approval
  of every collected setting.
  DATA_8xbJJgTh_END

## Whole-setup design — agreed product direction, not implementation approval
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: nfr
- content:
  DATA_KOeifquj_START
  Status: Design for approval. The direction is agreed; implementation details below
  are proposed technical choices. The current binary still uses embedded knowledge
  and makes no network requests.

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
  DATA_KOeifquj_END

## Whole-setup design — preserved boundaries and architectural direction
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: nfr
- content:
  DATA_SIdaXJsd_START
  Continue using Rust, the existing CLI/text/JSON interfaces, unprivileged read-only
  collection, manual changes only, private-path redaction and immutable history.
  The process guard still controls selected-game configuration and binary reads.
  No inspected library or adaptation script is executed. Included, configured and
  historically observed evidence retain their distinct meanings.

  The previous three real-setup proposals have **not** been approved. The withdrawn
  Space Marine 2 frame-generation exclusion also remains suspended.

  | Approach discussed | Tradeoff | Decision |
  | --- | --- | --- |
  | Embedded, largely game-specific catalog | Simple offline reproduction, but duplicated rules and growing manual game/version maintenance | Replace as the primary architecture; retain existing historical captures |
  | Deterministic, version-aware lookups with reusable checks | Requires source adapters and reviewed semantics, but shares knowledge across every game using a component | Selected by the user |
  | LLM-assisted research layered over the checks | Could interpret unstructured reports, but adds inference dependence, cost and another source of unsupported claims | Deferred; not part of the core or this implementation |

  The chosen approach still needs domain knowledge. Automation can fetch data,
  extract recognized formats, identify changes and evaluate predicates. It cannot
  turn arbitrary prose or a variable-name match into a verified tuning rule.

  Keep the collection, provenance, action vocabulary, source references, review
  gates and snapshot machinery. Change the primary assessment inputs to normalized
  component capabilities and setting definitions. Game IDs belong in collectors,
  identity mapping and declarative compatibility supplements, not in general
  setting evaluators.
  DATA_SIdaXJsd_END

## Proposed design — knowledge distribution, coverage manifests and review
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: schema
- content:
  DATA_Wua1jBHO_START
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
  DATA_Wua1jBHO_END

## Proposed design — provider resolution and selected-game runner guard
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  DATA_lBs5TnCy_START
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
  DATA_lBs5TnCy_END

## Proposed design — normalized definitions and closed expression vocabulary
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: schema
- content:
  DATA_FlLuPj5J_START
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
  DATA_FlLuPj5J_END

## Proposed design — reusable decisions, manual actions and shared resolver
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  DATA_h5pQ0ExD_START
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
  DATA_h5pQ0ExD_END

## Whole-setup design — evaluation, weighting and presentation are separate
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  DATA_Lw6fy2cr_START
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
  DATA_Lw6fy2cr_END

## Whole-setup design — breadth of the coverage matrix
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: nfr
- content:
  DATA_NTBppre4_START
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
  DATA_NTBppre4_END

## Proposed design — declarative game supplements and research boundaries
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  DATA_ljFe023Q_START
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
  DATA_ljFe023Q_END

## Proposed design — declared retrieval, offline mode and cache policy
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: protocol
- content:
  DATA_if6SmBvf_START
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
  DATA_if6SmBvf_END

## Proposed design — isolated knowledge retrieval and storage
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: nfr
- content:
  DATA_VaUXhWN7_START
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
  DATA_VaUXhWN7_END

## Proposed design — reproducible bundle-based reports and history migration
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: schema
- content:
  DATA_ih15eni5_START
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
  DATA_ih15eni5_END

## Whole-setup design — delivery acceptance, not completed functionality
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: nfr
- content:
  DATA_K85tI98d_START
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
  DATA_K85tI98d_END

## Proposed design — implementation choices still to confirm
- source: docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md
- type: nfr
- content:
  DATA_RTSIZJwg_START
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
  DATA_RTSIZJwg_END
