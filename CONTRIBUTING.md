# Contributing

Use English for code, identifiers, comments, CLI output, documentation, catalog
text and commit messages. Contributions are accepted under the project's MIT license.

Follow [PLAN.md](PLAN.md) and record implementation choices in
[`docs/decisions.md`](docs/decisions.md). Keep the coverage overview and source
register current. Run `python3 scripts/validate.py` before submitting changes;
this is the shared local/CI gate. Use `cargo lint` for a quick strict Clippy pass
and `cargo fmt --all` to apply formatting. Editor/LSP setup is documented in
[`docs/development.md`](docs/development.md).

The core must remain independent of the CLI and host collection. Do not add
networking, telemetry, automatic configuration changes, privilege escalation or
runtime inspection to MVP code. Avoid inspecting real user data in tests: use
synthetic fixtures with invented paths, account identifiers and secrets.

Dependencies must satisfy `deny.toml`. Read third-party code to understand formats,
but do not copy or closely translate copyleft code. Sources need pinned revisions,
locations, dates and licensing context. Rules stay draft until human review is
recorded; documentation inspection alone does not enable recommendations.

Add dependencies when used, rather than preinstalling the whole planned stack.
New collection behavior needs coverage, privacy and write-boundary verification.
The initial crate forbids unsafe code; any later low-level guard requirement must
be narrowly scoped and documented before that policy changes.

Create a clear commit at each completed engineering phase. Keep the phase's
implementation status and outstanding source-review gates explicit. Regenerate
and review schemas/goldens with `cargo run --locked --example update_contracts`
only when intentionally changing their contracts; tests must not update them.
