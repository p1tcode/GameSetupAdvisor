## Summary

<!-- Briefly describe what this PR changes and why. -->

## Type of change

- [ ] Bug fix
- [ ] New feature or launcher integration
- [ ] Advice rule / tweak catalog / knowledge TOML update
- [ ] Documentation or packaging update
- [ ] Refactor / performance / test improvement

## Checklist

- [ ] `cargo fmt --all --check` passes
- [ ] `cargo check --locked --workspace --no-default-features` passes
- [ ] `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` passes
- [ ] `cargo test --locked --workspace --all-features` passes
- [ ] If GTK UI code changed: `xvfb-run -a cargo test --locked --workspace --all-features -- --ignored --test-threads=1` passes with zero GTK/Adwaita criticals
- [ ] If `data/knowledge/**` or `docs/**` changed: `python3 -I -B scripts/generate_docs.py --check` passes
- [ ] If schemas changed: `python3 -I -B scripts/generate_schemas.py` was run and checked in
- [ ] Preserves `unsafe_code = "forbid"`, GTK `4.14` / libadwaita `1.5` API compatibility, and `PrivatePath` redaction
