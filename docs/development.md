# Development

## Setup and launch

`rust-toolchain.toml` pins Rust 1.99.1 with rustfmt, Clippy, rust-analyzer and
rust-src. Dependency validation also requires cargo-deny:

```sh
rustup component add --toolchain 1.99.1 rust-analyzer rust-src clippy rustfmt
cargo install cargo-deny --version 0.20.2 --locked
```

CLI-only development does not need the desktop feature:

```sh
cargo run --locked --bin gsadvisor -- --help
```

Desktop builds and all-feature checks need a C toolchain, pkg-config and
distro-managed GTK >=4.14 / libadwaita >=1.5 development libraries. The approved
binding versions and native linkage boundary are in
[desktop dependencies](desktop-dependencies.md).

```sh
pkg-config --modversion gtk4 libadwaita-1
./scripts/dev.sh
./scripts/dev.sh cli --help
```

This launches the development preview without running validation. Native Wayland
is preferred; X11 is a separate supported backend. Run as a normal user.

`python3 scripts/install_desktop.py` builds a release binary and installs it in
your local application menu. Use `--debug` for a development build, `--binary PATH`
to install an existing binary, or `--prefix PATH` to stage the install elsewhere.
`--uninstall` removes the installer's executable, desktop entry, icon and metadata;
use the same prefix if staging. A receipt limits asset updates/removal to unchanged
owned files. Existing unrelated files, modified assets and symlinks are refused.
Ordinary write failures restore the previous files. Saved app data is preserved.
`desktop-file-utils` is optional for desktop-entry validation and cache refresh.

`python3 scripts/package_release.py` builds a locked Linux release and writes a
deterministic archive under `target/dist/`. Use `--skip-build` only for the exact
release binaries already tested. It records binary/payload hashes, ELF library and
GLIBC requirements, and normal/build dependency notices from offline Cargo metadata.
`SOURCE_DATE_EPOCH` controls archive timestamps (default 0); deterministic archive
bytes do not imply independently reproducible Rust binaries. System libraries are
not bundled. Python >=3.11 and binutils `readelf` are required. Release installation
can be checked with `--prefix` in a temporary directory without launching the app.

## Validation

```sh
python3 scripts/validate.py
```

The code gate also requires `appstreamcli` (package `appstream`) to validate
application metadata offline.

The shared local/CI script checks formatting, all-feature compilation, strict
Clippy, rust-analyzer LSP diagnostics, Rust and Python tests, rustdoc, binary builds, unprivileged CLI behavior, generated PE
fixtures, settings/inspection/collection smoke tests and both dependency graphs.
It stops on the first failure and does not install missing tools.

| Focus | Command |
| --- | --- |
| Formatting | `cargo fmt-check` (apply with `cargo fmt --all`) |
| Compilation | `cargo check-all` |
| Strict lint | `cargo lint` |
| Rust LSP diagnostics | `python3 scripts/check_rust_lsp.py` |
| Rust tests | `cargo test-all` |
| Python contracts | `/usr/bin/python3 -I -B -m unittest discover -s tests -p 'test_*.py'` |
| Code portion of shared gate | `python3 scripts/validate.py --group code` |
| Dependency portion | `python3 scripts/validate.py --group dependencies` |

Cargo aliases live in `.cargo/config.toml`. Python contracts run in the code gate;
some also wrap focused Rust tests.
The shared gate does not run the native desktop driver or establish installed,
keyboard, screen-reader or host-Wayland acceptance. CI provisions GTK/libadwaita
and desktop-entry tools; a configured workflow is not proof of a remote pass.

Runtime smoke scripts expect host debug binaries in `target/`. Avoid custom
target-directory/cross-compilation overrides for that gate. Dependency downloads
and advisory updates may access the network; the application currently does not.
Process lifecycle tests need real Linux process semantics: a sandbox can affect
parent-death behavior. Diagnose an environment failure before changing the product.

For documentation-only changes, inspect affected Markdown links and run
`git diff --check`. Do not rerun the entire native suite for prose changes.

## Native UI checks

The isolated widget test exercises intersecting category/status/priority filters,
live priority counts, reset and per-result persistence, draft preview, detail selection, narrow light/dark
layouts and library search, including Unicode matching, filtered selection identities,
refresh and separation of manual profiles from discovered games. Controlled discovery
also checks safe dialog defaults, dismissal, focus restoration and failure recovery. It is opt-in
because it requires a display:

```sh
dbus-run-session -- xvfb-run -a -s '-screen 0 1440x1100x24' env GDK_BACKEND=x11 GDK_SCALE=1 GSK_RENDERER=cairo GTK_A11Y=none cargo test --locked --all-features --lib desktop::settings_view::tests::filters_details_and_responsive_layout -- --ignored --test-threads=1
```

Set `GSA_TEST_SCREENSHOT_DIR` to an existing temporary directory to save preview
PNGs. These use synthetic data and do not establish host-Wayland acceptance.
History checks use temporary stores: explicit save, capture-time preservation,
restart/reopen, chronological comparison, category filtering, narrow/light/dark
layouts, interrupted-result withholding, copyable failure details and dismissed
dialogs staying closed, and confirmed removal with safe cancel/default responses.
They never write into the user's saved history.

`scripts/check_desktop.py` contains tracer, lifecycle, guard and keyboard checks;
`scripts/diagnose_wayland_publication.py` collects focused observer diagnostics.
The five production lifecycle cases cover assessment continuation, quit and worker
cleanup. Slow discovery uses the controlled GTK test above; the old large-file
fixture finished too quickly in release builds to establish active discovery.
Guard checks verify explicit Retry after blocked and interrupted assessments,
including fresh evidence and preservation of the selected installation.
The accessibility observer discards a whole sample when an owned widget is
explicitly marked [defunct](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/enum.StateType.html)
during navigation. It requires a fresh complete tree within the original deadline;
unknown API failures, foreign processes and failed actions still fail the check.
Use synthetic fixtures, private HOME/XDG and private D-Bus/accessibility sessions.
Observe only owned processes and keep host private data and clipboard untouched.
Run guard/inspection scenarios separately from other GSA assessments or UI suites.
Their hostile helpers deliberately affect same-user process visibility; private
HOME, D-Bus and display sessions do not provide separate process namespaces.
Development tools include distro Python GI/Atspi and D-Bus; Xvfb is only for X11.
For invisible native Wayland checks, use the installed `kwin_wayland` virtual
backend with a private compositor, bus and HOME:

```sh
python3 scripts/check_desktop.py --suite guard --backend wayland --wayland-display headless
```

Use `--suite lifecycle` for quit/worker checks and `--binary PATH` to test an
existing build. Missing compositor support fails explicitly; it never falls back
to the host desktop. This is not keyboard or screen-reader acceptance.

The keyboard suite sends real Tab/Shift+Tab, Enter, Space, Escape and Ctrl+Q events
only to its owned Xvfb display; Wayland is rejected before launch. It checks game
library search/clearing, selection, assessment, category and priority filtering/reset,
retained filters, setting/evidence dialogs, focus return, whole-evidence selection
with Ctrl+A, Ctrl+C and Copy all against the private Xvfb clipboard, read-only text,
and safe quit-dialog dismissal during active work. It also checks semantic heading
levels, associated filter labels, setting descriptions and polite assessment
announcements through AT-SPI, including copy confirmation, quiet timer updates and navigation:

```sh
python3 scripts/check_desktop.py --suite keyboard --backend x11
```

The history case explicitly saves two synthetic assessments, restarts the app,
reopens the first result, compares exact values and copies details with real keys.
It verifies immutable history and unchanged game/launcher data in private storage.
The same case cancels removal with Enter and Escape, confirms one removal and saves
the retained current result again with its original content and identity.

These checks do not launch a screen reader or play speech. They verify the events
and semantics available to assistive technology; actual Orca use and keyboard
behavior on the host Wayland session remain separate acceptance checks.

Prefer display-free tests during ordinary work. The native driver defaults to
isolated Xvfb (`--backend x11`), which does not open windows on the user's desktop.
`--backend wayland` without `--wayland-display headless` uses the host desktop and
can steal focus. Agree a new short testing window before each visible batch or
focus-sensitive interaction; close owned windows promptly. Do not alter compositor
rules or other applications.
The 2026-11-06 testing window is closed; earlier permissions do not carry forward.

Label the backend actually observed. X11, headless, synthetic and actual
host-Wayland evidence are distinct. Current passes and remaining recovery failures
are recorded in [PLAN](../PLAN.md#verification-and-remaining-acceptance). Unavailable or unrun checks
must stay explicit; a repaired test observer does not establish product acceptance.

## Language server

Use the rustup-managed `rust-analyzer` from the project root. The checked-in
`rust-analyzer.toml` enables all Cargo features and Clippy checks with warnings
treated as errors. The pinned toolchain includes rust-src for standard-library
navigation. The same configuration is used by the LSP validation client:

```sh
python3 scripts/check_rust_lsp.py
python3 scripts/check_rust_lsp.py src/desktop/mod.rs
```

The script starts a real LSP session, waits for workspace loading and requests
native diagnostics for each Rust file in `src/` and `tests/` (or the supplied files).
Errors, warnings, unlinked files and incomplete runs fail the check. Clippy runs
separately in validation; editors use it on save. The LSP process ends after each
check, so this does not attach to or reconfigure a running editor.
The client retries an explicitly retriggerable diagnostic cancellation at most
three times within its original timeout, following
[LSP 3.17](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#diagnosticServerCancellationData).
Repeated cancellations and all other errors still fail validation.

The previous machine-specific Neovim setup is retained in
[Git history](archive.md); personal editor configuration is not a project prerequisite.
