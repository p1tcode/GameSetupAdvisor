# Phase 0 technical probes

Performed: 2026-10-31. These probes inform decisions; they are not implemented
product capabilities or a substitute for Phase 2 integration tests.

## PE parsers

Temporary probe artifacts are under `/tmp/opencode/gamesetupadvisor-pe-probe/`.
Only the findings are part of the project. Minimal C and resource inputs were
written for the probe and compiled with Clang, lld-link and llvm-rc into synthetic
x86 and x64 DLLs. No game binary was read, loaded or executed.

The consumer imports `synthetic_provider` from a synthetic provider DLL, exports
`synthetic_feature`, and embeds fixed/string version information `1.2.3.4`.
The parsers read ordinary byte buffers, with no executable mapping.

| Check | object 0.40.0 | pelite 0.10.0 (`std`, default features disabled) |
| --- | --- | --- |
| PE32 and PE32+ headers | Passed | Passed |
| Import library | Passed | Passed |
| Named imported symbol | Passed | Not independently checked |
| Named export | Passed | Export lookup returned `Misaligned` on both fixtures |
| Resource-directory presence | Passed | Passed |
| Fixed version information and version string | High-level decoder not identified | Passed |
| Empty and 1/32/64/128-byte truncated headers | All rejected | All rejected |

Decision: start Phase 2 with `object` for PE structure and evaluate a bounded
version-resource decoder, with `pelite` as a possible supplement. Do not enable
`pelite`'s `unsafe_alignment` feature to work around this probe. Parser integration
still needs malformed-resource tests, fuzzing, limits and a worker process.
The truncated-header checks are a small smoke test, not a parser robustness claim.

## Process visibility

A synthetic child was made non-dumpable with `prctl(PR_SET_DUMPABLE, 0)`. The probe
and child ran as the normal user with empty effective capabilities.

- `stat`, `status`, `cmdline` and `cgroup` remained readable.
- `exe` and `cwd` returned EACCES.
- The real UID from `status` matched the user.
- The proc directory was **not** root-owned on this host (`fs.suid_dumpable = 2`).
  Directory ownership is therefore unsuitable as the same-user identity test.
- One full pass over 217 same-user processes took approximately 11 ms, with no
  basic-metadata read errors in that pass. This is a sample, not a latency bound.
- PID 1 was systemd; the three inspected container/sandbox marker files were absent.
  Such checks remain heuristics, not proof of complete host visibility.

No command lines, environment values or process identities are stored in these
notes. The synthetic child was terminated and reaped by the probe.

Decision: retain `/proc` polling and the existing allowlist. Basic unreadable
identity fails closed; denied `exe`/`cwd` permits partial-insight classification
from the other signals. No `environ` access is justified by this probe.

The documentation comparison found that inotify cannot identify the originating
process and also observes the analyzer's own reads. It is not a replacement for
process polling. No privileged fanotify/netlink experiment was performed. Real
launcher-chain detection, start latency, worker termination deadlines and PID
namespace rejection remain Phase 2 validation work; 250 ms / 1 s are still proposed
targets, not measured guarantees.

## Configuration formats and local inventory

Only presence, bounded key-name checks and package versions were retained.
Inspected Steam files were stable during the key-name probe. Their contents,
account IDs, paths and actual launch options were not copied into fixtures.

- Steam key observations: `libraryfolders`/`path`/`apps`; `AppState`/`appid`/
  `name`/`installdir`/`buildid`; `CompatToolMapping`; and the
  `UserLocalConfigStore` → `Software` → `Valve` → `Steam` → `apps` key candidates,
  including `LaunchOptions`. Key presence alone does not verify precedence.
- Faugus 2.5.4 and 2.5.5 pinned `path_manager.py` sources agree on the relevant
  XDG config, environment and game paths, as well as state `running-games.json`.
- Those Faugus modules perform migration work at import time: never import or
  execute them to discover configuration. Read their source as text.
- Faugus has no local game records; Heroic has no local configuration. Synthetic
  fixtures are required, with coverage restricted to their verified shape.
- Native Steam data and Flatpak Steam data both exist. An unavailable Flatpak
  executable means actual Flatpak installation remains unverified.

See `coverage.md` and `tests/fixtures/README.md` for inventory and fixture scope.

## Build and privilege checks

- Rust 1.99.1 was installed by rustup for the project pin; no global default changed.
- Both binaries built. Formatting, Clippy with warnings denied, and the two CLI
  integration tests passed.
- The smoke check ran all available help/version entry points as a non-root user
  with `CapEff = 0`, and with elevation-command traps and isolated XDG paths.
- The same smoke check passed inside an unprivileged, network-less namespace
  using `unshare --user --map-current-user --net`.
- cargo-deny 0.20.2 passed advisories, bans, licenses and sources. It reported only
  unused entries in the intentionally broader permissive-license allowlist.
- CI is configured but has not run on GitHub until the changes are pushed.
