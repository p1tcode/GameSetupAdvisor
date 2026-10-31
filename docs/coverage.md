# Coverage and development-machine inventory

Checked: 2026-10-31. Package versions, directory presence and explicitly selected
configuration key names were inspected. No personal configuration values, game
names, account IDs or command lines are reproduced here.

## Implemented coverage

| Area | Current state |
| --- | --- |
| CLI | Register named manual profiles, list, check and inspect text/JSON, both schemas, help/version; both binary names |
| Core | Typed facts, conservative version comparison, bounded launch parsing, deterministic rule evaluation and redaction |
| Quality | Formatting, Clippy, rule/parser/CLI tests, JSON Schema validation, text/JSON goldens, unprivileged smoke check, cargo-deny and CI |
| Launcher adapters | None implemented |
| Rule engine / game analysis | Three source-pinned draft settings; hypothetical reviewed rules tested; real recommendations pending human review |
| PE parser / process guard | Explicit level-2 PE32/PE32+ inspection through a bounded demand-read cache, streaming hashes, 1 GiB file ceiling, normal imports/exports, fixed numeric versions; `/proc` guard and bounded worker; synthetic native/Wine-style targets verified |
| Reports / snapshots | Versioned text/JSON report chain implemented; snapshot/history storage remains Phase 4 |

Manual assertions are recorded as such; they are not detected facts. The registration
path is not inspected by `register` or `check`. See [Phase 1 contracts](phase1.md) for exact supported fields,
grammar, limits, schema and exit codes. The core currently models only the component
families and feature facts needed by the initial catalog; system-profile collection,
launcher identity/build detection and additional version grammars remain later work.

`inspect` uses a separate [versioned envelope](../schemas/inspection-v1.json).
Coverage is limited to explicit selections, normal imports and recognized symbols.
Delay imports, dynamically selected DLLs, Authenticode, actual API use and fork
identity are not established. Real launcher early-start chains remain unverified;
the report always includes that gap. [Phase 2 verification](phase2.md) distinguishes
synthetic results from launcher coverage. Generated fixtures cover the former
64 MiB boundary and the new 1 GiB ceiling; no real game binary is part of the
automated suite. Separate guarded local checks successfully parse the user's
Space Marine 2 root/retail executables and root-level `libxess.dll`. See
[large-file bounds](large-pe.md).

## Observed environment

| Component | Observed version / state | Fixture implication |
| --- | --- | --- |
| Rust | 1.99.1; rustfmt, Clippy, rust-analyzer and rust-src available | Toolchain pin and LSP initialization verified |
| Steam native | Distribution package `1.0.0.87-3`; data present | Package version is not the Steam client's format/build version |
| Steam Flatpak | Data directory present; `flatpak` unavailable on PATH | Installation and runtime availability unverified |
| Faugus | `2.5.4-1` | Config and environment filenames present; no `games.json`; synthetic data needed |
| Lutris | `0.5.22-3` | XDG data directory present; legacy config directory absent |
| Heroic | `2.22.4-1` | Native configuration and Flatpak data directory absent |
| GOverlay | `1.9.4-1.1` | Format integration pending |
| MangoHud | `0.8.4-1.1` | Release/commit relationship still needs checking |
| Proton-CachyOS SLR | `1:11.0.20261015-1` | Package label does not alone identify the effective prefix DLL |

## Adapter coverage matrix

| Adapter | Research basis | Synthetic fixtures | Implementation status |
| --- | --- | --- | --- |
| Steam native | Local key-only observations; client build not pinned | Minimal VDF/ACF shapes with invented values | Pending; no version coverage promised |
| Steam Flatpak | Data directory only | None | Pending |
| Faugus 2.5.4 | Pinned path source and local key presence | Global config and empty game list | Pending; non-empty game schema unverified |
| Faugus 2.5.5 | Pinned path source, compared with 2.5.4 | Shared synthetic path/key shape | Pending; not installed locally |
| Lutris 0.5.22 | Prior research in PLAN.md, needs adapter-specific source register entries | None | Pending |
| Heroic 2.22.4 | Prior research in PLAN.md, needs adapter-specific source register entries | None | Pending |

Future coverage declarations must enumerate format revision, installation type,
fields, precedence rules, fixtures, and unsupported behavior. Unknown versions
must not silently inherit coverage from a nearby version.
