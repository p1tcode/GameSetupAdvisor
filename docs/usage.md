# Games, profiles and information sources

Normal use is automatic. Saved manual profiles remain separate fallback inputs;
they contain your declarations, not synchronized launcher settings.

## Automatic workflow

Run from the repository directory after building. `GAME` below is the exact key
shown by `discover`; replace the placeholder with that key. It is not a path or
bare Steam App ID. `--json` selects structured output.

```sh
./target/debug/gsadvisor discover
./target/debug/gsadvisor analyze GAME
./target/debug/gsadvisor analyze GAME --json
```

Discovery reads identity/index metadata, including while games run. Stop the
selected game before `analyze`; the guard blocks collection or aborts on detected
startup. Supported launcher/configuration sources supply configured declarations,
system collection supplies static hardware/driver details, and automatic binary
selection supplies included-file evidence in the same report, with source labels.
Game-side integration and actual runtime use cannot always be established offline;
unsupported or inconclusive evidence stays unknown instead of becoming a required
manual entry. Optional manual input remains available for unusual setups/testing.

Use `integrations` to view policies. For example, `integrations heroic-flatpak
disabled` skips that launcher instance. `auto` discovers when present; `enabled`
also reports a missing instance. See [Phase 3 coverage](phase3.md) for exact
formats and limitations. Manual registrations appear in discovery too; automatic
analysis uses their paths only. Use `check` to assess their saved manual facts.

## The names in manual commands

| Name | Meaning | Example |
| --- | --- | --- |
| `GAME` | Your saved game label, chosen with `register` and shown by `list` | `space-marine-2` |
| `PROFILE` | The name of an independent saved input set for that game | `default`, `low-latency` |
| `--path` | Full game-directory path, supplied when registering each profile | `/games/Space Marine 2` |
| `--file` | A file path starting **inside** the selected record's saved directory | `client_pc/root/bin/pc/Warhammer 40000 Space Marine 2 - Retail.exe` |

`GAME` is not a Steam App ID, executable name or path. Profiles are local records,
not launcher presets. A profile named `low-latency` enables nothing by its name.
Its values depend entirely on the inputs supplied when that record was created.

`--profile` is optional on `register`, `check` and `inspect`; omission always means
`default`. There is no remembered active profile. Profiles do not inherit values
from one another, and each registration saves its own game directory.

## What is saved in a profile?

Registration stores:

- The game/profile labels and the supplied absolute game directory.
- Recognized settings parsed from your `--launch-options` and `--env` arguments.
  The currently recognized names are `PROTON_USE_WINED3D`,
  `PROTON_VKD3D_LOWLATENCY`, `VKD3D_LOW_LATENCY_OFFSET` and `STEAM_COMPAT_CONFIG`.
- Optional manual declarations: runner family/version/revision, low-latency VKD3D
  revision, graphics API, GPU vendor, frame generation, component presence and
  game-side integration.
- Source labels and parsing diagnostics that explain the saved values.

Only supplied values are used. `--env` describes an environment value manually;
the application does not read your shell's gaming environment. Recognized literal
assignments in `--launch-options` override matching `--env` values. This parser
supports a limited assignment syntax; see [the exact grammar](phase1.md#launch-option-grammar-and-precedence).
Original launch-command text and unrecognized fields are discarded.

Omitted or unsupported information stays **unknown**. For example, a saved
`PROTON_VKD3D_LOWLATENCY=1` describes a requested selection. It does not prove
that Steam currently uses it, the required component exists, or the game uses it.

Registrations are create-only and are not automatically refreshed. To record
different inputs, register a new profile and explicitly provide all inputs you
want it to contain. Saving or selecting a profile never changes launcher or game
settings. Private registration files live in
`$XDG_CONFIG_HOME/gamesetupadvisor/registrations/` (normally
`~/.config/gamesetupadvisor/registrations/`). Reports hide the actual directory.

## Which command reads which information?

| Information | `check` | `inspect` |
| --- | --- | --- |
| Saved game/profile labels | Labels the assessment | Labels the inspection |
| Saved game directory | Loaded with the record; no access to that directory | Used for process matching and as the base of `--file` paths |
| Saved launch/environment settings | Assessed against built-in rules | Not used for the inspection |
| Saved runner/GPU/API/feature declarations | Used as manual evidence | Not used for the inspection |
| Current Steam/Faugus/Lutris/Heroic settings | Not collected | Not collected |
| Selected DLL/EXE contents and metadata | Not collected | Read statically under the guard |
| Process metadata | Not collected | Read from the guard's allowlist to check visibility and target startup |
| Hardware, drivers, current in-game settings or historical game logs | Not collected | Not collected |
| Actual feature use, FPS or latency | Not measured | Not measured |

`check` uses this tool's saved inputs and bundled rules. In its text/JSON output,
`launch_options` means the parsed text supplied at registration, and `environment`
means values supplied through `--env`. Neither source label means that current
launcher settings were read. `manual` identifies a direct declaration.

`inspect` currently examines normal PE imports/exports and fixed numeric version
data, and records file identity and a SHA-256 content hash. **PE** is the Windows
DLL/EXE file format. **Imports** are references to libraries/functions declared by
that file; **exports** are symbols it exposes. These are evidence of file contents,
not of configured or active features. Only recognized names are reported; imports
do not trigger additional file reads. Version declarations do not identify a fork
or establish that the component is genuine.

The inspection report is separate: it does not update a saved profile or become
input to a later `check`. Selecting two profiles with the same game directory and
the same files therefore gives the same kind of static evidence even if their
saved launch settings differ (guard timings can vary).

## Worked example: Space Marine 2

First find the game/profile labels already saved:

```sh
./target/debug/gsadvisor list
```

For existing profiles named `default` and `low-latency`, review their saved inputs:

```sh
./target/debug/gsadvisor check space-marine-2 --profile default
./target/debug/gsadvisor check space-marine-2 --profile low-latency
```

To inspect the executable, stop the game and remove the saved game-directory
prefix from the full filename. For example:

```text
Saved game directory: /games/Space Marine 2
Full file:            /games/Space Marine 2/client_pc/root/bin/pc/Warhammer 40000 Space Marine 2 - Retail.exe
Value for --file:     client_pc/root/bin/pc/Warhammer 40000 Space Marine 2 - Retail.exe
```

The relative part is the same if the saved game directory is elsewhere:

```sh
./target/debug/gsadvisor inspect space-marine-2 --profile default \
  --file "client_pc/root/bin/pc/Warhammer 40000 Space Marine 2 - Retail.exe"
```

Here `space-marine-2` selects the saved game label, `--profile default` explicitly
selects its directory record, and `--file` chooses one file within that directory.
The current terminal directory is not the base for `--file`. Quote paths with
spaces; absolute selections, `.`/`..`, symlinks and files over 1 GiB are refused.
Files are hashed in 64 KiB chunks; parsing reads selected PE regions into a
64 MiB cache. A large executable no longer needs to fit entirely in that cache.
Complex layouts and slow storage can still reach parser/worker limits; see
[large-file inspection](large-pe.md).

## Reading the result

- `$GAME` is the hidden saved game directory. `<file-1>` means the first `--file`
  argument; `<file-2>` means the second. Filenames are hidden in shareable reports.
- **Included** means declared/present in the evidence, not enabled or used.
- **Configured** in a `check` report means the saved input describes a requested
  setting. Its origin tells you where that saved value came from.
- **Runtime use: unknown** means the tool has not established actual game use.
- **Partial / exit 3** means a report was produced with incomplete evidence or
  draft rules. It does not by itself mean the command failed.
- **Guard: Completed** only describes process monitoring. Check the successful-file
  count and each file result to see whether any binary evidence was collected.
- **TooLarge** (in JSON, `too_large`) means the file exceeded the current 1 GiB
  ceiling and no binary contents were parsed. This is a work bound, not something
  to correct in the saved profile.
- **ParserLimit** (`parser_limit`) means the bounded PE-data cache, read-count or
  structure budget was exhausted. File size below 1 GiB alone does not guarantee
  that its layout can be decoded. No incomplete evidence is reported as success.
- **Partial process insight** means some allowed process metadata could not be
  read; the guard used the available fields. It is separate from a file-size error.
- **Blocked / exit 4** means the guard refused collection before file inspection.
  **Aborted / exit 5** means it stopped an inspection after monitoring detected
  startup, lost visibility or became stale.

Draft rules currently withhold recommendations. Inspection is explicitly limited
to selected files and implemented process signals; real launcher-chain detection
is still unverified. See [Phase 2 details](phase2.md) for limits and verification.
