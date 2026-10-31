# Phase 2: guarded static inspection

Implemented: 2026-10-31. The [guard contract](process-guard.md) was written before
implementation. Phase 1 registrations and report schema remain readable and
unchanged; `check` continues to evaluate only stored facts.

## Usage and result contract

Start with [games, profiles and information sources](usage.md) for terminology and
a worked example. The selected profile supplies the saved game directory to
`inspect`; its manual launch settings and feature declarations are assessed by
`check` separately. Inspection does not update either profile or assessment.

```sh
gsadvisor inspect GAME --profile default --file bin/game.exe --file bin/d3d12.dll
gsadvisor inspect GAME --file bin/game.exe --json
gsadvisor schema --inspection
```

Choose 1..32 relative files. The registered absolute root and every selected path
component must be physical (no symlinks). Parent traversal, dot components, special
files and files over 64 MiB are refused. There is no directory search. Each public
file slot is the one-based selection order (`$GAME/<file-N>` in text); filenames
and private paths are absent from JSON. Collection does not save snapshots.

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

## Verification

The local Rust suite passed all 41 tests, strict Clippy, formatting and rustdoc.
The development runner also passed from outside the repository and launched help.

The shared `scripts/validate.py` gate includes:

- 18 isolated real CLI settings cases: on/off/unspecified, precedence, quoting,
  dynamic syntax, invalid values, compatibility flags, offsets -1/0/100/500/501,
  and disabled/DLSS frame-generation declarations. Configured facts are preserved;
  runtime use stays unknown and draft advice stays withheld.
- Programmatically generated x86/x64 PE fixtures with D3D12 imports, a recognized
  export and fixed file/product versions. No real game binary or executable code
  is required for these fixtures. Generation is checked for reproducibility.
- 5,120 truncated inputs and 8,192 bounded deterministic mutations, plus cyclic
  resources and invalid version data. A separate [libFuzzer target](../fuzz/README.md)
  is provided for longer coverage-guided campaigns.
- Synthetic procfs classification: same real UID, zombie/vanished processes,
  unreadable basic fields, namespace hints, PID reuse, both collection levels,
  stale monitoring, startup in the second preflight scan and later-poll abort.
- Worker supervision: hanging/crashing/flooding workers, process-group cleanup,
  parent identity and installed resource limits, strict protocol decoding, size
  bounds and cancellation without admitting later jobs.
- Real CLI and `/proc` integration with isolated synthetic processes: unrelated
  `sleep` allowed; copied native `sleep`, Wine Z-drive arguments, relative EXE
  arguments and non-dumpable same-user targets blocked. These are not launcher tests.
- Startup while a 16 MiB synthetic file is being inspected: abort, worker reap,
  and an inotify assertion that the next selected file was never opened. The
  first local run completed cancellation about **115 ms after target spawn**,
  below the 1 s test bound. This includes detection and cleanup, not just kill time.
- Changed content and replaced directory entries invalidate results; killing the
  supervisor terminates its worker. Content/mode/mtime/tree fingerprints verify
  the successful inspection's write boundary, including private registrations.
- JSON Schema validation, blocked-text golden output, redaction, unprivileged
  smoke checks and offline level-0/guarded-inspection evaluation in unprivileged
  network namespaces (guarded inspection keeps a non-root UID).
  Namespace availability is explicitly reported; mapped-root inspection fails
  closed. Host-visibility-restricted CI runs explicitly report unavailable live
  scenarios rather than claiming they passed.

## Limits and next phase

### User-reported real-installation result

The user ran `check` on a Space Marine 2 profile and `inspect` on its retail
executable. The assessment correctly displayed the manually saved low-latency
selector as `1`, with the remaining undeclared prerequisites unknown. Draft rules
still withheld recommendations independently of those missing inputs.

The executable was refused with `TooLarge`: it exceeds the current 64 MiB limit.
The exact size was not recorded, and no binary contents were parsed. `Guard:
Completed` meant monitoring finished, not that file inspection succeeded. The
text renderer now distinguishes the successful-file count and explains size and
process-visibility limitations in plain language. This user report does not
establish real launcher-chain coverage or a working full-game assessment.

Bounded large-PE handling is required follow-up before claiming coverage for this
installation. The planned normal workflow automatically collects launcher/system
configuration and relevant static evidence into one assessment; manual profiles
and explicit per-file inspection are development/fallback entry points.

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

Production recommendations remain draft-gated pending human source/applicability
review. Static references are not fed into manual settings as configured/runtime
facts. Phase 3 will add version-scoped launcher/configuration adapters behind the
same guard admission boundary.
