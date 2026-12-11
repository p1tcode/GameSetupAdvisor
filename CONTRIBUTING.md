# Contributing to GameSetupAdvisor

Thank you for your interest in contributing to GameSetupAdvisor! Contributions are accepted under the project's [MIT license](LICENSE), and all participants are expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

Use English for code, comments, tests, and documentation.

## Getting Started

1. Check [ROADMAP.md](ROADMAP.md) for current scope and [Architecture](docs/architecture.md) for the 10-crate workspace layout.
2. Follow [Development setup](docs/development.md) to install Rust (`1.88+`, pinned to `1.99.1` in `rust-toolchain.toml`) and GTK4 (`4.14+`) / libadwaita (`1.5+`) development headers.
3. For small fixes, open a pull request directly. For major architectural changes, new launcher providers, or new advice rules, open an issue first to align on design and primary sources.

## Engineering Principles

- **Memory safety:** `unsafe_code = "forbid"` is enforced across all workspace crates, binaries, and tests.
- **GTK / libadwaita floor:** Desktop UI code (`crates/gsa-desktop`) must remain strictly compatible with `gtk4` `v4_14` and `libadwaita` `v1_5` with zero GTK/Adwaita criticals or warnings.
- **Unprivileged, read-only collection:** Keep collection bounded, unprivileged, and strictly read-only. Never execute inspected game binaries, Proton scripts, or launcher configs.
- **Explicit writes & privacy:** Only mutate user profiles, launcher configs, or mod directories on explicit user action, using `open_user_dir_pinned` (`O_NOFOLLOW` on app-owned descendants), `flock`, atomic writes, and `.gsa-orig.bak` backups. Preserve `PrivatePath` redaction across reports, logs, UI labels, and `debug-bundle` exports.
- **Shared core evaluation:** Desktop (`gsa-desktop`) and CLI (`gsadvisor`) share `gsa-collect`, `gsa-advice`, `gsa-launch`, and `gsa-workspace` so recommendations stay identical.
- **Dependencies:** Any new crate must comply with `deny.toml` (`cargo-deny`) and preserve `--locked` builds. Keep `gsa-run` minimal (depending only on `gsa-launch` and `rustix`).

## Adding or Updating Advice Rules

- Rules live declaratively in `data/knowledge/rules/*.toml` or `data/knowledge/advice.toml`, environment variables live in `data/knowledge/env_vars.toml`, and game/engine probes live in `data/games/*.toml` and `data/engines/*.toml`.
- Every published rule must cite pinned primary upstream documentation (Valve Proton, DXVK, VKD3D-Proton, Mesa, NVIDIA, Linux kernel, Gamescope, or launcher source/docs), define clear applicability conditions and counterexamples, and include a reversible rollback step. Do not import third-party prose or copyleft code.
- After editing `data/knowledge/**`, `data/games/**`, or `data/engines/**`, regenerate reference docs and verify them:
  ```sh
  python3 -I -B scripts/generate_docs.py
  python3 -I -B scripts/generate_docs.py --check
  ```

## Checks Before Submitting a PR

Run the verification suite locally before opening a pull request:

```sh
cargo fmt --all --check
cargo check --locked --workspace --no-default-features
cargo clippy --locked --workspace --no-default-features --all-targets -- -D warnings
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
GTK_A11Y=none xvfb-run -a -s "-screen 0 1280x900x24 -nolisten tcp" cargo test --locked --workspace --all-features -- --ignored --test-threads=1
python3 -I -B scripts/generate_docs.py --check
appstreamcli validate --pedantic --no-net data/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml
```

If you change serialized report schemas (`gsa-core`, `gsa-collect`, `gsa-snapshots`), regenerate schemas with `python3 -I -B scripts/generate_schemas.py` and review contract diffs carefully. For documentation-only PRs, run `python3 -I -B scripts/generate_docs.py --check`, verify internal Markdown links, and run `git diff --check`.
