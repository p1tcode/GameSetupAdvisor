# Development

## Prerequisites

`rust-toolchain.toml` pins Rust **1.99.1** (`rust-version = "1.88"` minimum in `Cargo.toml` for `let_chains`) with `rustfmt`, `clippy`, `rust-analyzer`, and `rust-src`. Dependency validation also uses `cargo-deny`:

```sh
rustup component add --toolchain 1.99.1 rust-analyzer rust-src clippy rustfmt
cargo install cargo-deny --version 0.20.2 --locked
```

### Distro Build Dependencies

Desktop builds and all-feature checks need a C toolchain, `pkg-config`, and distro-managed **GTK 4.14+** / **libadwaita 1.5+** development headers (see [Desktop dependencies](desktop-dependencies.md)):

| Distribution | Command |
| --- | --- |
| **Debian / Ubuntu (24.04+)** | `sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev desktop-file-utils appstream xvfb xauth dbus-x11 at-spi2-core python3-gi gir1.2-atspi-2.0 gir1.2-gtk-4.0` |
| **Fedora (41+)** | `sudo dnf install gcc pkgconf-pkg-config gtk4-devel libadwaita-devel desktop-file-utils appstream xorg-x11-server-Xvfb xauth dbus-x11 at-spi2-core python3-gobject gtk4` |
| **Arch Linux / CachyOS** | `sudo pacman -S --needed base-devel pkgconf gtk4 libadwaita desktop-file-utils appstream xorg-server-xvfb xorg-xauth at-spi2-core python-gobject` |

For headless CLI-only builds (`--no-default-features`), GTK4 and libadwaita headers are not required:

```sh
cargo check --locked --workspace --no-default-features
cargo run --locked --no-default-features -p gsa-cli --bin gsadvisor -- --help
```

## Setup and Launch

```sh
pkg-config --modversion gtk4 libadwaita-1
./scripts/dev.sh
./scripts/dev.sh cli --help
```

`./scripts/dev.sh` performs a `pkg-config` preflight check and launches the desktop preview without running the full validation gate. Run as a normal unprivileged user.

- **Local user install:** `python3 scripts/install_desktop.py` builds and installs `gsadvisor-desktop`, `gsadvisor`, `gsa-run`, `.desktop` entry, and icons under `~/.local` (`--uninstall` removes owned files while preserving user profiles and snapshots).
- **Release tarball:** `python3 scripts/package_release.py` builds a locked Linux release archive under `target/dist/` with checksums and dependency notices.
- **Portable AppImage:** `python3 scripts/package_appimage.py` packages an `x86_64` AppImage including LGPL/system and Cargo dependency license notices.

## Generated Docs & Schemas

Whenever you edit `data/knowledge/**`, `data/games/*.toml`, `data/engines/*.toml`, or report types:

```sh
python3 -I -B scripts/generate_docs.py        # Regenerate docs/reference/*.md
python3 -I -B scripts/generate_docs.py --check # Verify docs match TOML catalogs
python3 -I -B scripts/generate_schemas.py      # Regenerate schemas/*.json
```

To preview the documentation site locally (requires `mdbook`):

```sh
mdbook serve --open
```

## Validation

```sh
python3 -I -B scripts/validate.py --group code
```

| Focus | Command |
| --- | --- |
| Formatting | `cargo fmt --all --check` (or `cargo fmt-check`) |
| Headless build & lint | `cargo check --locked --workspace --no-default-features` and `cargo clippy --locked --workspace --no-default-features --all-targets -- -D warnings` |
| Full compilation & strict lint | `cargo check-all` and `cargo lint` |
| Rust tests | `cargo test --locked --workspace --all-features` (or `cargo test-all`) |
| GTK widget tests (Xvfb) | `GTK_A11Y=none xvfb-run -a -s '-screen 0 1280x900x24 -nolisten tcp' cargo test --locked --workspace --all-features -- --ignored --test-threads=1` |
| Python contract & E2E tests | `python3 -I -B -m unittest discover -s tests -p 'test_*.py'` |
| AppStream metadata | `appstreamcli validate --pedantic --no-net data/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml` |
| Generated docs check | `python3 -I -B scripts/generate_docs.py --check` |
| Dependency license & advisory audit | `python3 -I -B scripts/validate.py --group dependencies` |
| Rust LSP diagnostics (opt-in) | `python3 -I -B scripts/validate.py --group lsp` |

Cargo aliases live in `.cargo/config.toml`. For documentation-only edits, run `python3 -I -B scripts/generate_docs.py --check`, verify internal Markdown links, and check `git diff --check`.

## Native UI Checks

GTK widget tests run automatically in CI under `xvfb-run` (`--ignored --test-threads=1`), and a bounded 4-test E2E smoke subset runs on every PR. The full AT-SPI E2E suite (`tests/test_e2e_desktop.py`, `tests/test_e2e_lifecycle.py`) and `scripts/check_desktop.py` run under private Xvfb or headless `kwin_wayland --virtual` sessions with isolated temporary `HOME`/`XDG_*` directories so host user data and the active desktop session remain untouched:

```sh
python3 -I -B -m unittest discover -s tests -p 'test_e2e_desktop.py' -v
python3 scripts/check_desktop.py --suite guard --backend wayland --wayland-display headless
```

Set `GSA_TEST_SCREENSHOT_DIR` to an existing temporary directory to capture light/dark UI PNGs during GTK widget tests. Keep all desktop code strictly within the `gtk4` `v4_14` and `libadwaita` `v1_5` API floor with zero GTK/Adwaita criticals or warnings.

See [Roadmap](../ROADMAP.md) for current project scope and [Architecture](architecture.md) for crate layout.

## Language Server

The checked-in `rust-analyzer.toml` enables all Cargo features and Clippy checks. `scripts/check_rust_lsp.py` runs `rust-analyzer` diagnostics on demand (`python3 scripts/validate.py --group lsp` or `--lsp`).
