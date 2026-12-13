# Security Policy

## Supported Versions

Security fixes are applied to the latest release series on `main`:

| Version | Supported |
| --- | --- |
| `0.2.x` / `main` | Yes |

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

Instead, report vulnerabilities privately using [GitHub Security Advisories](https://github.com/p1tcode/GameSetupAdvisor/security/advisories/new).

Please include:
- A clear description of the vulnerability and affected component (`gsa-run`, `gsa-collect`, `gsa-storage`, `gsa-desktop`, etc.).
- Steps to reproduce or a minimal proof of concept.
- Potential impact (for example, environment variable injection, symlink traversal, or private path disclosure).

We will acknowledge receipt and work on a fix and coordinated disclosure before publishing details.

## Security Boundaries & Design Guarantees

- **No `unsafe` Rust:** `[workspace.lints.rust] unsafe_code = "forbid"` applies across all workspace crates, binaries, and test targets.
- **No execution of inspected content:** Game executables, Wine prefixes, Proton scripts, `protonfixes`, and launcher configs are read with bounded parsers and never executed.
- **Symlink-safe app writes:** `open_user_dir_pinned` validates user-chosen base directories without breaking `/home -> var/home` setups, and enforces `O_NOFOLLOW` / `openat2(RESOLVE_NO_SYMLINKS)` on app-owned and mutated descendants, paired with `flock` and atomic replacement.
- **`gsa-run` allowlist & hard-deny filter:** Dynamic linker, shell hook, and runtime root variables (`LD_*`, `PATH`, `BASH_ENV`, `PYTHON*`, `WINEPREFIX`, `STEAM_COMPAT_DATA_PATH`, etc.) are hard-denied even in opt-in Tier 2 `custom_env`.
- **Offline by default:** Zero telemetry and zero background network calls; opt-in lookups use `curl -q` with HTTPS redirect host allowlisting and bounded responses.
- **Path redaction:** `PrivatePath` scrubs `$HOME`, `$USER`, and private filesystem paths from exported reports, snapshots, logs, and `debug-bundle` outputs.
