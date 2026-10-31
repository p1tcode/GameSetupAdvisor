# Phase 2 guard and worker contract

This contract is written before the Phase 2 implementation. Its tests use synthetic
processes and PE files; real launcher-chain coverage remains separately declared.

## Admission and states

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

Before any game-area open, the monitor performs a fresh second scan. All opens
are admitted through one synchronized guard permit. Publishing an abort and
admitting file jobs are serialized. Once abort is published, no new guarded open
is admitted. Previously admitted operations can be in flight. No new worker opens
an inspected path: the supervisor passes one already-open read-only descriptor.

## Bounds and cancellation

The initial poll target is 100 ms. A scan/heartbeat older than 250 ms invalidates
admission; the supervisor checks every 10 ms while a worker runs. A detected start,
lost insight or stale monitoring aborts active inspection. The worker's process
group is killed and reaped, targeting termination within 1 s of detection. These
are measured operational bounds, not real-time guarantees under arbitrary kernel
I/O stalls, suspension or scheduler starvation.

Each procfs field is capped at 64 KiB; scans stop at 16,384 directory entries,
1,024 command-line fields per process, 16 MiB total retained argument bytes or
the stale-scan threshold. Exceeding a bound blocks/aborts rather than treating a
truncated observation as complete. Descendant traversal uses a bounded queue.

Each worker handles one file, with a 5 s wall timeout, 2 s CPU limit, 512 MiB
address-space limit, zero core/file-output allowance and a bounded stdout protocol.
The child sets a parent-death kill signal and checks its expected parent identity
before reading. The parent re-executes only its own binary, never a game executable.
Worker protocol and parent identity are checked before parser output is accepted.

Paths are explicit relative selections (maximum 32), with no `..`, absolute paths,
symlink traversal or recursive discovery. The registered root must be a physical
absolute path; it is traversed descriptor-relatively without following symlinks,
only after preflight. This avoids needing unguarded canonicalization to bootstrap
identity. Non-regular files and files larger than 1 GiB are refused. Intermediate
and root symlinks require the user to supply the physical path instead.

File identity is device/inode/size/mtime/ctime plus SHA-256. Two full streaming
hashes use a fixed 64 KiB buffer. Parsing between them uses a demand-read cache,
capped before allocation at 64 MiB of payload and 4,096 read requests (including
repeats). Overlapping cache entries are counted separately. A single oversized
PE section can exceed this budget even if the whole file is below 1 GiB.
The worker checks metadata and content before/after parsing; the supervisor confirms the selected directory
entry still identifies the same file. Changed results are discarded. Successful
earlier files may remain in an aborted report with their own completed provenance.
This detects observed changes; it is not an atomic filesystem snapshot. See
[large-file inspection](large-pe.md) for the bounded I/O and verification details.

## Evidence and privacy

PE32/PE32+ structure, recognized imports/exports and fixed numeric version resources
are data only. Imports indicate included API references; they do not establish a
configured API, active use, low-latency integration or component fork/revision.
Unknown/malformed/unsupported information remains explicit. No inspected library
is loaded, executed or mapped with executable permissions.

File slots identify the order of explicit `--file` arguments. Public paths are
`$GAME/<file-N>`; arbitrary filenames, import/export strings and version-resource
strings are not copied to reports. Only an enumerated symbol/library vocabulary
and numeric metadata are exported. JSON stdout is separate from diagnostics.

Blocked/aborted/partial/internal statuses use exit codes 4/5/3/1 respectively.
Draft-rule recommendations stay disabled. The guard protects inspection, and
does not assert anti-cheat compatibility or performance improvements.

## Required verification

- Settings-on/off/offset/precedence/unknown scenarios through the actual CLI.
- Preflight blocking; unrelated/launcher processes; PID reuse/exit; denied basic
  fields versus partial symlinks; synthetic non-dumpable processes; both levels.
- Startup during inspection, a hanging/crashing worker, parent death, worker
  output limits, resource/file-size limits, identity changes and no later opens.
- Synthetic x86/x64 imports/exports/version resources, malformed/truncated data,
  bounded mutation fuzzing, and a reusable coverage-guided fuzz target.
- Content/mode/mtime/tree write-boundary checks, schema validation, redaction,
  unprivileged operation and a network-less namespace check where supported.
