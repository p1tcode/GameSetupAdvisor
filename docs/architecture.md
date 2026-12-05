# Architecture

One Rust package supplies a shared library, two CLI aliases and an optional
GTK/libadwaita desktop binary. Start with the module relevant to the change;
this map replaces the generated codebase inventory.

| Area | Code | Responsibility |
| --- | --- | --- |
| Entry points | `src/main.rs`, `src/bin/`, `src/lib.rs` | CLI aliases and desktop feature boundary |
| CLI | `src/cli/` | Command parsing, orchestration and exit status |
| Collection | `src/collection/` | Launcher discovery, guarded configuration, system facts and binary selection |
| Guard / inspection | `src/guard/`, `src/inspection/` | Process admission, bounded static PE worker and evidence validation |
| Core settings | `src/model.rs`, `src/catalog.rs`, `src/rules.rs`, `src/rules/` | Typed facts, version-scoped settings and same-setting resolution |
| Advice | `src/advice/` | Separate source-scoped decision/case evaluation |
| Workspace | `src/workspace/` | Background service, installation/session state and redacted report projections |
| Desktop | `src/desktop/` | Native library, workspace (advice / inspect), dialogs and themes |
| History / storage | `src/snapshots/`, `src/storage.rs` | Immutable captures, comparison, marks and private manual registrations |
| Knowledge / contracts | `data/`, `schemas/`, `tests/` | Embedded catalogs, versioned schemas and synthetic/golden contracts |

## Assessment flow

1. Discovery reads supported identity/index metadata and retains private `Game`
   handles. Public summaries identify separately selectable installations.
2. Explicit assessment revalidates the selected installation and starts its guard.
   `Host`/`Collector` restrict reads and record provenance, issues and budgets.
   If a process's command line becomes empty during a scan, the guard rechecks
   its state/identity through the same open process directory. A terminal state or
   `PF_EXITING` with exactly one remaining thread confirms exit. For multiple
   threads, two matching task inventories and stable identities must prove every
   task is exiting, within 64 tasks and a five-millisecond verification budget.
   An exiting leader gets at most two one-millisecond waits and state rechecks.
   Unverified siblings, unreadable or unexplained empty metadata still stop
   collection. Optional failure details retain only read stage, error category and
   numeric/state fields, never process identities, paths or command lines.
3. Static inspection re-executes the invoking binary with a read-only descriptor.
   Shared worker dispatch runs before Clap or GTK initialization. The parent
   validates worker identity, output, file identity and cancellation.
4. The collector assembles an `AutomaticReport` from facts, guard outcome,
   setting evaluation, artifact context and advice. Interrupted collection
   withholds actions. Native selection excludes Windows-only setting results.
5. CLI renders text/JSON. Desktop uses `WorkspaceService` and `WorkspaceSession`
   to keep work off GTK's main loop, then projects the report into safe UI values.

The service permits one operation at a time. Progress is coalesced separately from
reliable terminal delivery. Attempt tokens and installation keys prevent stale
results from replacing another installation's report. Earlier usable results stay
available when a later attempt fails.

## Current integration seams

There are two assessment representations: `report.settings` and `report.advice`.
`workspace/settings.rs` projects both into typed display rows without changing the
capture. `desktop/settings_view.rs` switches between two modes:
`settings_view/workspace_view.rs` renders the advice split view (recommended-change
list, single-item detail pane, Quick apply), and Inspect renders Diagnostics
(`settings_view/overview.rs`), the Settings inventory and Evidence. Narrow windows
open item details in a native dialog. Review status, withheld actions and redaction
remain part of the projection boundary.
Explicit draft preview recreates proposals through the shared evaluator only when
the captured catalog matches. It leaves captured bytes and published actions intact.

`workspace/launch_builder.rs` turns actionable advice into copyable Steam launch
options and GOverlay items (global vs per-game scope, built-in toggle vs custom
variable). `workspace/goverlay_export.rs` is the only code that writes outside the
app's own data: it finds GOverlay installs, builds an import plan from the items
the user selected, and patches `bgmod.conf` only after the confirmation dialog in
`desktop/goverlay_dialog.rs`, with symlink rejection, a `.bak` backup and atomic
replacement. `desktop/session_log_dialog.rs` guides the optional Proton log import;
`desktop/theme.rs` holds the color palettes.

Advice currently consumes the full automatic report. New evaluator work should
prefer focused typed inputs; avoid building another collection path or frontend
rule engine. Some declarations use string keys across collectors/evaluators;
centralize or type them when changing those interfaces.

Snapshot IDs hash canonical captured bytes. Preserve omission semantics for
compatible additions; version incompatible formats explicitly. Comparisons and
reassessment use stored facts and cannot manufacture current host observations.
`workspace/history` runs explicit save/list/load/compare/remove operations on a single
bounded worker, mutually exclusive with desktop collection. A separate read-only
worker projects the latest saved capture per installation onto library cards after
discovery, save or removal. A live attempt takes precedence. Saving uses the
displayed attempt's original start and finish times, not the time the button was
pressed. Reopening keeps the current session result intact. Visual comparisons
use the canonical comparison and safe report projections; settings, file identity,
system context, coverage and advice remain separate. Incomplete attempts never
turn missing records into confirmed setting changes. No automatic saving or
reassessment is introduced. The worker finishes an explicit save after the native
main loop closes; immutable publication and existing private storage checks apply.
Removal requires confirmation, installation identity and validated private records;
it unlinks one capture and its optional separate mark, retaining other captures and
the local instance ID. Cleanup/durability warnings after unlinking are distinguished
from failures that leave the capture intact. The current in-memory result is retained.
Frame-limit goals use the shared `collection/frame_limits.rs` projection. Optional
`target_fps` and `maximum_fps` capture metadata are mutually exclusive preferences;
conflicting or invalid goals stay unresolved. They never feed advice or count as
configuration changes. The desktop FPS goal and frame-limit overview controls are paused.

Graphics configuration uses `collection/graphics_config.rs` for bounded literal
declarations and shared source/PCI context. Its restoration decisions stay in the
advice evaluator. Settings search uses the redacted card projection, not raw evidence.

`proton_config` preserves a closed set of literal switch values and can explain
exact-script semantics without changing stored facts or approving a tuning action.
`launcher_config` records saved profile order and checkboxes; that order does not
make a generated launch route verified. `wrappers` uses the same guarded host
boundary for regular-file metadata only. Explicit paths and location candidates
stay distinct, private paths are discarded, and wrappers are never executed.
All three additions are optional in older automatic reports and snapshots.

Controller collection compares saved GameMode controls with exact ananicy rules
matching installed filenames. Rule/type data is bounded to 512 files, 4 MiB and
65,536 lines; each directory inventory has depth, entry and directory limits.
Names and paths are discarded. The host operation budget is 32,768, with the existing
60-second and 64-MiB configuration limits unchanged. Saved rule values and scan
coverage compare separately in history. Only the advice evaluator publishes a
conditional action; collection and desktop projection never infer active contention.
Existing snapshots omit the new configuration field when empty.

Controller power checks use explicit GameMode governor settings, bounded CPU-policy
sysfs reads and the standard `game-performance` script's size/hash. Sysfs page-sized
metadata is admitted separately from the 128-byte value limit. falcond collection
reads single-line configuration and at most 64 profiles per selected directory;
explicit user fields override by profile name. Installed-file matches remain
conditional clues. Unknown syntax, incomplete inventories and generic Proton
fallback do not authorize changes. Profile names, paths and scripts stay private.
The optional power/profile fields preserve old captures and compare configuration,
installed components, system policies and collection coverage separately.

Optional GPU names come from bounded reads of the installed PCI database, with
source identity and file hash retained. Names are presentation metadata: advice
does not use them and hardware comparisons ignore label-only updates. Old captures
omit the optional field and retain their canonical bytes.

Types, schemas and tests define the implemented contracts. Earlier detailed
references remain in [the archive](archive.md). [PLAN](../PLAN.md) holds the
current product scope and visual UI requirements.
