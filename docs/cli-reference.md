# CLI Reference

GameSetupAdvisor installs two command-line binaries:

- `gsadvisor` (also aliased as `gamesetupadvisor`) — discovery, guarded assessment, `gsa-run` profile management, launcher wiring, mod remediation, snapshots, online lookups, and diagnostics bundles.
- `gsa-run` — lightweight launch wrapper used in launcher commands (`gsa-run %command%`).

All `gsadvisor` subcommands support `--json` for machine-readable output and respect `NO_COLOR` when rendering terminal tables.

---

## `gsadvisor` Subcommands

### Discovery & Assessment

- **`gsadvisor discover [--json]`**
  Lists discovered games across enabled launcher integrations and manual registrations. Read-only; safe while games are running.
- **`gsadvisor analyze <GAME_KEY> [--session-log <PATH>] [--target-fps <1..1000> | --maximum-fps] [--preview-advice] [--include-ignored] [--json]`**
  Runs a guarded automatic assessment for one discovered game. Fails closed with exit code `4` if the target game is running (or `5` if it starts mid-collection).
- **`gsadvisor analyze --all [--target-fps <1..1000> | --maximum-fps] [--preview-advice] [--include-ignored] [--json]`**
  Assesses all discovered games in parallel using a single shared `HostSnapshot`.
- **`gsadvisor integrations [<INSTANCE> <auto|enabled|disabled>] [--json]`**
  Displays or updates per-launcher-instance collection policies.

### Launch Profiles & Launcher Wiring (`gsadvisor profile`)

- **`gsadvisor profile path [--json]`** — Prints the launch profile store directory.
- **`gsadvisor profile list [--json]`** — Lists configured global and per-game launch profiles.
- **`gsadvisor profile show [<GAME_KEY_OR_ID> | --global] [--resolved] [--json]`** — Shows a raw profile or the resolved Global + Per-Game cascade.
- **`gsadvisor profile set (<GAME_KEY_OR_ID> | --global) [OPTIONS]`** — Updates environment variables, wrappers, splash, or Gamescope settings:
  - `--env KEY=VAL` (repeatable), `--unset KEY` (repeatable)
  - `--wrapper <game-performance|gamemoderun>` (repeatable), `--disable-wrapper <NAME>` (repeatable)
  - `--enabled <true|false>`, `--launch-splash <true|false>`
  - Gamescope flags: `--gamescope-enable`, `--gamescope-width`, `--gamescope-height`, `--gamescope-nested-width`, `--gamescope-nested-height`, `--gamescope-window-mode`, `--gamescope-refresh-rate`, `--gamescope-unfocused-refresh`, `--gamescope-framerate-limit`, `--gamescope-filter`, `--gamescope-sharpness`, `--gamescope-scaler`, `--gamescope-hdr`, `--gamescope-adaptive-sync`, `--gamescope-mangoapp`, `--gamescope-backend`, `--gamescope-grab-cursor`, `--gamescope-grab-keyboard`, `--gamescope-expose-wayland`, `--gamescope-steam`, `--gamescope-rt`, `--gamescope-immediate-flips`, `--gamescope-prefer-vk-device`, `--gamescope-prefer-output`, `--gamescope-orientation`, `--gamescope-drm-mode`.
- **`gsadvisor profile clear (<GAME_KEY_OR_ID> | --global) ...`** — Clears selected fields or deletes a profile.
- **`gsadvisor profile enable-launcher (<GAME_KEY> | --global) [--dry-run] [--json]`** — Wires `gsa-run` into the target launcher config (with running-launcher safety checks and `.gsa-orig.bak` backup).
- **`gsadvisor profile disable-launcher (<GAME_KEY> | --global) [--dry-run] [--json]`** — Removes `gsa-run` from the launcher config cleanly.
- **`gsadvisor profile restore-launcher (<GAME_KEY> | --global) [--dry-run] [--json]`** — Restores the pre-GSA launcher backup.
- **`gsadvisor profile enable-steam-all [--dry-run] [--json]`** — Enables `gsa-run` offline across all discovered native/Snap Steam games.
- **`gsadvisor profile clean-fps-conflict <GAME_KEY> [--dry-run] [--json]`** — Removes conflicting `fps_limit` entries from `MangoHud.conf` or GOverlay `bgmod.conf` (with automatic backups).

### Ignored Advice Rules (`gsadvisor rules`)

- **`gsadvisor rules list [--game <GAME_KEY>] [--json]`** — Lists globally ignored rules and per-game ignored rules (stored under `$XDG_CONFIG_HOME/gamesetupadvisor/ignored_rules.json` and shared with the desktop app).
- **`gsadvisor rules ignore <RULE_KEY> (--game <GAME_KEY> | --global) [--json]`** — Ignores an advice rule globally or for one discovered game.
- **`gsadvisor rules restore <RULE_KEY> [--game <GAME_KEY>] [--json]`** — Restores a previously ignored rule from global and/or `--game` scope.

### Host System Fixes (`gsadvisor system-fix`)

- **`gsadvisor system-fix --list [--json]`** — Lists allowlisted OS-level sysctl/rlimit fixes (`vm-max-map-count`, `split-lock-mitigate`, `rlimit-nofile`) and `pkexec` availability.
- **`gsadvisor system-fix <FIX> [--dry-run] [--apply] [--json]`** — Inspects the exact drop-in plan and manual/undo commands, or applies it via `pkexec` when `--apply` is explicitly passed.

### Anti-Cheat Mod Remediation (`gsadvisor remediate`)

- **`gsadvisor remediate <GAME_KEY> (--quarantine | --disable | --restore) [--file <REL_PATH>...] [--dry-run] [--json]`**
  - `--quarantine`: moves conflicting proxy/mod files into `<game_root>/.gsa-quarantine/` with a SHA-256 manifest.
  - `--disable`: renames conflicting files in place to `<name>.disabled`.
  - `--restore`: verifies SHA-256 digests and restores quarantined or disabled files when destinations are free.
  - Refuses to run if the target game is running (exit code `4`).

### Snapshots & History (`gsadvisor snapshot`)

- **`gsadvisor snapshot save <GAME_KEY> [--session-log <PATH>] [--target-fps <1..1000> | --maximum-fps] [--json]`**
- **`gsadvisor snapshot list [<GAME_KEY>] [--json]`**
- **`gsadvisor snapshot show <SNAPSHOT_ID> [--json]`**
- **`gsadvisor snapshot compare <BEFORE_ID> <AFTER_ID> [--json]`**
- **`gsadvisor snapshot mark <SNAPSHOT_ID> <worked-well|unmarked> [--json]`**
- **`gsadvisor snapshot reassess <SNAPSHOT_ID> [--json]`**
- **`gsadvisor snapshot remove <SNAPSHOT_ID> [--json]`**

### Opt-In Online Lookups (`gsadvisor network`)

- **`gsadvisor network status [--json]`**
- **`gsadvisor network enable [--json]`**
- **`gsadvisor network disable [--json]`**
- **`gsadvisor network lookup <GAME_KEY> [--online] [--json]`**

### Manual Profiles, Schemas, Diagnostics & Shell Integration

- **`gsadvisor register <GAME> --path <DIR> ...` / `list` / `check` / `inspect`** — Manual input profiles and standalone static PE inspection.
- **`gsadvisor schema [--automatic | --discovery | --inspection | --snapshot | --comparison | --reassessment]`** — Prints the JSON Schema (draft 2020-12).
- **`gsadvisor debug-bundle [--output <PATH>] [--note <TEXT>...] [--json]`** — Exports a path-redacted diagnostics JSON bundle from the in-memory `tracing` ring buffer for bug reports.
- **`gsadvisor completions <bash|zsh|fish>`** — Prints deterministic shell completion scripts.
- **`gsadvisor manpage`** — Prints a deterministic `gsadvisor(1)` roff man page.

### Exit Codes

| Code | Meaning |
| --- | --- |
| `0` | Success |
| `1` | Unexpected execution or I/O error |
| `2` | Invalid CLI arguments, unknown game key, or safety validation rejection |
| `3` | Partial analysis coverage (expected when facts are incomplete or runtime state is unverified) |
| `4` | Blocked by running-game guard (`RunningGameCheck`) |
| `5` | Aborted mid-collection because the target game started |

---

## `gsa-run` Usage

```sh
gsa-run [--dry-run] [--strict] [--game <profile-id> | --global-only] [--] <command> [args...]
gsa-run --version
gsa-run --help
```

| Flag / Env | Behavior |
| --- | --- |
| `--dry-run` | Print resolved environment, wrappers, Gamescope args, and command without executing; fail closed on invalid profile JSON |
| `--strict` | Fail closed on config/index/schema errors before launching |
| `--game <profile-id>` | Force a specific per-game profile instead of auto-matching via `index.json` |
| `--global-only` | Apply only `global.json` |
| `GSA_DISABLE=1` | Emergency bypass: skip all GSA profiles/wrappers and `exec` `<command>` directly |
