# Contributing

Use English for code, comments, output and documentation. Contributions are
accepted under the project's MIT license.

Start with [PLAN.md](PLAN.md) for scope and current work, then read only the
references relevant to the change. [Architecture](docs/architecture.md) maps the
code; [development](docs/development.md) describes builds and checks.

## Engineering

- Keep deterministic evaluation independent of collection and presentation.
  Desktop and CLI must share assessment conclusions.
- Preserve unprivileged, bounded, read-only collection, process-guard admission,
  privacy and evidence distinctions. Never execute inspected content or apply
  game/system settings. Test with synthetic data and invented identities.
- Keep current schema and snapshot compatibility. Review intentional contract
  changes using `cargo run --locked --example update_contracts`; tests must not
  regenerate their expected outputs.
- The project owner delegates recommendation review and approval to the coding
  agent. Evaluate documented behavior, exact source revisions, applicability,
  counterexamples and change/undo steps; record the reviewer and decision before
  publishing. Ask the owner only for missing intent or facts the assessment cannot
  establish, not technical sign-off. Passing tests alone do not justify advice;
  unsupported claims stay draft and uncertain applicability stays conditional.
- Add dependencies when used, following `deny.toml` and the existing
  [desktop dependency decision](docs/desktop-dependencies.md). Do not copy or
  closely translate copyleft code. Application unsafe code is forbidden.
- Networking is deferred from the current milestone. Its eventual design must
  disclose public lookups and preserve the prohibition on private uploads and telemetry.

## Checks and documentation

Run focused checks while editing and the shared validation gate for code changes;
see [development](docs/development.md#validation) for its current limits. For
documentation-only changes, check affected references and `git diff --check`.

Keep README for startup, PLAN for current work, and reference docs for contracts.
Update the relevant document when behavior changes. Record a durable decision
only when it changes an enduring constraint; use commit messages for implementation
history. Avoid duplicate status files, generated planning summaries, phase ledgers
and repeated test counts. Historical material is recoverable through
[the archive index](docs/archive.md), not a parallel source of current instructions.
