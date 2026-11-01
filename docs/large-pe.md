# Bounded large-file PE inspection

The initial 64 MiB **whole-file** limit is replaced with a 1 GiB admission ceiling
and bounded-memory I/O. `inspect` keeps the same command, JSON schema and evidence
semantics. EXEs and DLLs use the same path. Automatic discovery/assessment remains
Phase 3 work.

## Read and memory contract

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

## Regression coverage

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

`scripts/check_inspection.py` verifies complete hashes independently, samples
worker peak RSS, checks file mode/mtime/size/content preservation, and exercises
startup cancellation, modification, replacement and parent death using a 96 MiB
synthetic file. The startup scenario suspends the admitted worker so its lifetime
does not depend on hashing speed; cancellation must kill and reap it before any
later selection opens. Live-host checks explicitly report unavailable process visibility.

The development profile optimizes only `sha2` so local debug builds do not spend
the worker's CPU budget in unoptimized cryptographic compression loops. Application
debug information and the worker's resource limits remain intact.

Verified locally on 2026-10-31: the full shared quality gate passed (50 Rust tests,
18 CLI settings cases, lifecycle checks, formatting, Clippy, rustdoc and dependency
checks). Both 96 MiB PE32 and 1 GiB PE32+ fixtures matched independent full-file
hashes, with sampled worker peak RSS of 6,684 KiB. Suspended-worker startup
cancellation completed in 116 ms and the next selection was not opened. The
standalone fuzz target compile-check also passed; this is not a long fuzz campaign.

User-reported local inspection parsed an 85,129,768-byte PE32+ executable and a
77,788,528-byte PE32+ DLL after the original 64 MiB refusal. Their combined local
run completed in 178 ms. These are observations from one setup, not timing
guarantees, evidence of runtime use or verification of real launcher chains.
