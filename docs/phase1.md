# Phase 1: manual-input core

This document records the original manual-input core. A registration binds a
user-chosen game/profile identity to an explicitly supplied game directory,
launch options and typed declarations; `check` assesses those saved inputs.

Phase 1 implements analysis level 0: pure assessment of explicitly supplied facts
stored in application-owned configuration. No game path is statted, canonicalized,
opened or executed. No launcher configuration, process list, logs, hardware data,
network service or subprocess is consulted. A game may be running during this
stored-input assessment; this is not a process-guard clearance for file inspection.

## Commands

```sh
cargo build --locked
./target/debug/gsadvisor register example --path /synthetic/library/game \
  --profile baseline --env STEAM_COMPAT_CONFIG=wined3d \
  --launch-options 'PROTON_USE_WINED3D=0 %command%'
./target/debug/gsadvisor list --json
./target/debug/gsadvisor check example --profile baseline
./target/debug/gsadvisor check example --profile baseline --json
./target/debug/gsadvisor schema
```

Game and profile IDs are non-sensitive, user-chosen labels: 1–64 lowercase ASCII
letters/digits, underscores or hyphens, starting with a letter/digit. A profile
defaults to `default`. Multiple named profiles use independent registrations.
`list` enumerates saved identities; it does not validate or assess their contents.

Optional registration declarations:

| Argument | Values / meaning |
| --- | --- |
| `--runner-family` | `valve_proton`, `cachyos_proton`, `unknown` |
| `--runner-version` | At most 128 bytes; only recognized numeric formats are exported |
| `--runner-revision` | Exact 40-character lowercase commit; not inferred from a version label |
| `--vkd3d-revision` | Exact low-latency fork commit; does not imply included or active use |
| `--graphics-api` | `d3d11`, `d3d12`, `vulkan`, `unknown` |
| `--gpu-vendor` | `nvidia`, `amd`, `intel`, `other`, `unknown`; manually declared, never detected here |
| `--frame-generation` | `disabled`, `dlss`, `fsr`, `external`, `unknown` |
| `--low-latency-component` | `present`, `absent`, `unknown`; included files only |
| `--low-latency-integration` | `present`, `absent`, `unknown`; the game-side API/marker contract required by the fork |

Omitted declarations remain unknown. These are **manual assertions**, not detected
facts. A generic Reflex label alone does not establish the fork's required marker
contract. External frame-generation implementations are currently opaque and
cannot satisfy variant-scoped rules. There is no declaration for observed runtime
use; that field stays unknown until a future historical-log collector exists.

### Launch-option grammar and precedence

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

## Storage and redaction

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

## Report and compatibility contract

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

| Exit | Meaning |
| --- | --- |
| 0 | Completed assessment, successful registration/list/schema/help/version |
| 1 | Internal/output error |
| 2 | Invalid usage, missing/invalid registration, unsupported schema, storage error |
| 3 | Partial report: draft rules, unknown prerequisites or input coverage gaps |
| 4 | Blocked (reserved for Phase 2) |
| 5 | Aborted (reserved for Phase 2) |

Reports use stdout; errors use stderr. A partial report is valid JSON, not an
internal failure. `scripts/dev.sh` forwards the application's exit code.

## Rules and the human-review gate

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

## Validation and the next I/O boundary

Run `python3 scripts/validate.py`. Tests cover both CLI names, named profiles,
schema validation and rejection, deterministic text/JSON goldens, unknown/version
boundaries, launch parsing, hypothetical combination rules, private storage,
symlink rejection, bounded input and unreadable target directories. The unprivileged
smoke check exercises registration and assessment with no executable helpers on PATH.
The production dependency graph has no HTTP client; JSON Schema test dependencies
disable external HTTP/file retrieval. Syscall-level network/worker isolation tests
belong to the later inspection/validation phases.

Verified 2026-10-31: all 24 tests and the full development runner pass; dependency
checks report no warnings.

To intentionally regenerate schema and goldens, run:

```sh
cargo run --locked --example update_contracts
```

Review the resulting diffs. Tests never regenerate their own expected outputs.

The host-collection interface is deferred until its first consumer in Phase 2;
its contract is read-only bounded file reads, metadata and directory enumeration
under a guard-issued permit, returning typed diagnostics. Environment/executable
lookup is separately allowlisted. No shell, network, write method or generic
subprocess capability is part of that interface. A fixture implementation must
exercise the same collectors. Application-owned registration writes remain a
separate boundary. This avoids pretending that a read-only trait alone prevents
side effects from external commands.
