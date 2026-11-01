# Development tooling

## Toolchain

The repository pins Rust 1.99.1, including Clippy, rustfmt, rust-analyzer and the
standard-library source component (`rust-src`). With rustup available, running
Cargo in the project installs missing pinned components. Explicit installation:

```sh
rustup component add --toolchain 1.99.1 rust-analyzer rust-src clippy rustfmt
cargo install cargo-deny --version 0.20.2 --locked
```

Run development tools as a normal user. Dependency installation and advisory
database refreshes can access the network. The current product binary makes no
network requests; the governing product requirements permit declared network
access. This permission does not authorize telemetry or private configuration
uploads.

## Language server

Use the `rust-analyzer` executable on PATH, with the project root as the working
directory. The rustup proxy selects the version from `rust-toolchain.toml`.
To verify the selected server:

```sh
rust-analyzer --version
rustup which rust-analyzer
```

### Neovim

Use Neovim 0.11 or newer with `nvim-lspconfig`. The development machine uses
Neovim 0.12.6, native `vim.lsp.config` / `vim.lsp.enable`, and `nvim-cmp`.
Rust support is configured in the existing personal LSP configuration at
`~/.config/nvim/plugin/lsp.lua`:

```lua
vim.lsp.config('rust_analyzer', {
    cmd = { 'rust-analyzer' },
    capabilities = require('cmp_nvim_lsp').default_capabilities(),
    settings = {
        ['rust-analyzer'] = {
            checkOnSave = true,
            check = {
                command = 'clippy',
                allTargets = true,
                extraArgs = { '--locked', '--', '-D', 'warnings' },
            },
            cargo = { features = 'all' },
        },
    },
})
vim.lsp.enable('rust_analyzer')
```

`nvim-lspconfig` supplies Cargo workspace discovery and passes these settings to
rust-analyzer during initialization. The capabilities line integrates the existing
`nvim-cmp` completion setup; omit it in a profile that does not use that plugin.
The rustup-managed server is used instead of installing another server through
Mason. Each Cargo workspace supplies its own toolchain selection.

Existing `LspAttach` mappings and format-on-save apply to Rust too. In the
configured development profile: `K` shows hover information, `gd` jumps to a
definition, `gr` finds references, `gl` shows diagnostics, `<F2>` renames,
`<F3>` formats and `<F4>` opens code actions. Formatting requests use rustfmt.

Restart Neovim after updating the personal configuration, then open a Rust file
from the project root. Inspect the active server with:

```vim
:checkhealth vim.lsp
:lua print(vim.inspect(vim.lsp.get_clients({ bufnr = 0, name = 'rust_analyzer' })))
```

Run the shared checks from Neovim while its current directory is the project root:

```vim
:!cargo lint
:!cargo test-all
:terminal python3 scripts/validate.py
:terminal ./scripts/dev.sh
```

The personal configuration applies these Rust settings to this Neovim profile;
the project documents the setup without changing other contributors' editor files.

Reference: [rust-analyzer configuration](https://rust-analyzer.github.io/book/configuration.html),
[Neovim LSP configuration](https://neovim.io/doc/user/lsp.html#vim.lsp.config()),
checked 2026-10-31.

## Validation

For one command that validates and then launches the CLI:

```sh
./scripts/dev.sh
./scripts/dev.sh --version
```

The runner accepts CLI arguments directly (or after an optional `--`), defaults to
`--help`, and stops before launch if validation fails. It resolves the project
directory from its own location. For example, `./scripts/dev.sh check demo --json`
validates and assesses a registered game. The runner forwards exit code 3 for a
partial report; this is expected while the catalog's rules are draft.

To run validation on its own:

```sh
python3 scripts/validate.py
```

The script uses the project root even when called from another working directory,
stops at the first failed check, and returns a nonzero exit code. It does not
install tools or rewrite source files. A missing cargo-deny produces an actionable
error rather than silently skipping dependency checks.

| Check | Command / policy |
| --- | --- |
| Language-server availability | `rust-analyzer --version` from the pinned toolchain |
| Formatting | `cargo fmt-check`; apply changes separately with `cargo fmt --all` |
| Compilation | `cargo check-all`; workspace, all targets and all features |
| Linting | `cargo lint`; same target coverage, `-D warnings` |
| Tests | `cargo test-all`; workspace/all features, including doctests |
| Documentation | `cargo doc-check` with `RUSTDOCFLAGS=-D warnings`; no dependency docs |
| Build | Both command names, locked dependency resolution |
| Runtime smoke | Existing unprivileged CLI check, empty effective capabilities and elevation-command traps |
| Dependencies | `cargo deny --locked check`; advisories, license allowlist, bans and sources |

Cargo aliases are defined in `.cargo/config.toml`. Locked commands keep dependency
resolution consistent with `Cargo.lock`. The documentation alias alone retains
Cargo's ordinary warning behavior; the shared validator promotes rustdoc warnings
to errors.

CI splits the same script into `--group code` and `--group dependencies` jobs.
The code group also verifies the installed language-server executable. The default
local invocation runs both groups. Runtime smoke tests currently target host
debug binaries in the default `target/` directory, so run the gate without a
custom cross-compilation target or target-directory override.
