# Privacy, Safety & Security

GameSetupAdvisor is engineered around strict unprivileged boundaries, memory safety, and explicit user consent.

## Memory Safety & Code Boundaries

- **`unsafe_code = "forbid"`** is enforced at the `[workspace.lints.rust]` level across all 10 workspace crates, libraries, binaries, and tests.
- **No dynamic code execution:** Scanned `proton` entry scripts, `umu-protonfixes` Python modules, launcher configs, and game executables (PE/ELF) are opened read-only and parsed with bounded pure-Rust decoders — never executed or interpreted.

## Privacy & Path Redaction

- **Zero telemetry:** GameSetupAdvisor never phones home, never collects analytics, and requires no API keys or accounts.
- **Offline by default:** ProtonDB and upstream `umu-protonfixes` lookups remain disabled until you explicitly opt in (`gsadvisor network enable` or the UI toggle). When enabled, `CurlTransport` runs with `-q` (`--disable` to ignore `~/.curlrc`), enforces an HTTPS host allowlist on redirects, and bounds response sizes.
- **Strict redaction (`PrivatePath`):** Filesystem paths containing `$HOME`, usernames, Steam account IDs, or custom directories are redacted before entering reports, saved snapshots, UI labels, `tracing` ring-buffer logs, or exported `debug-bundle` JSON files.

## Filesystem & Process Guard Guarantees

- **Symlink-safe storage (`open_user_dir_pinned`):** Trusts user-chosen base directories (supporting Bazzite / Fedora Silverblue `/home -> var/home` symlinks) while enforcing `O_NOFOLLOW` / `openat2(RESOLVE_NO_SYMLINKS)` strictly on app-owned and mutated descendants, plus `statat` fallback for `DT_UNKNOWN` filesystems (FUSE, NTFS-3G, exFAT, overlayfs).
- **Atomic writes & locking:** Profile and launcher writes acquire `flock`, preserve file permissions, write to a temporary file in the same directory, fsync, and atomically rename into place.
- **Reversible launcher edits:** Launcher configuration edits verify the target launcher is not currently running (`steam`/`steamwebhelper`, `lutris`, `heroic`, `faugus-launcher`), create an immutable `<file>.gsa-orig.bak` (`NOREPLACE`), and keep ring-rotated backups.
- **Guarded mod remediation (`RunningGameCheck`):** Quarantine, disable, and restore operations fail closed when the target game is running or when host process visibility is blocked (`GuardReason::HostVisibility`). Restores verify SHA-256 checksums recorded in `.gsa-quarantine/manifest.json` before moving files back.

## `gsa-run` Safety Boundaries

- **Closed Tier 1 allowlist + Hard-deny filter:** Arbitrary dangerous variables (`LD_PRELOAD`, `LD_LIBRARY_PATH`, `LD_AUDIT`, `PATH`, `BASH_ENV`, `PYTHON*`, `WINEPREFIX`, `STEAM_COMPAT_DATA_PATH`, etc.) can never be injected into launch profiles.
- **Fail-open launches:** Normal launches warn to `stderr` and skip broken config layers rather than blocking game startup; `--strict` and `--dry-run` remain fail-closed for validation.
