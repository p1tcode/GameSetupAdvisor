# Desktop dependencies

## Recorded adoption decision

The project user approved both scoped dependency and native-library decisions on
2026-11-03 (recorded 2026-11-02T23:51:06Z). The original response was
**Approve both scopes**. The complete review, artifact checksums, source references
and test-provisioning clarifications are preserved in [the archive](archive.md).
This summary preserves that scope; it does not approve additional dependencies.

| Item | Adopted scope |
| --- | --- |
| Rust GTK binding | `gtk4 =0.11.5`, feature `v4_14`, optional `desktop` feature |
| Rust Adwaita binding | `libadwaita =0.9.2`, feature `v1_5`, optional `desktop` feature |
| Exact Cargo license exception | `target-lexicon =0.13.5`, `Apache-2.0 WITH LLVM-exception`, as recorded in `deny.toml` |
| Native libraries | Distro-managed, dynamically linked GTK >=4.14 and libadwaita >=1.5 |
| Test tooling | Development-only Python GI/Atspi, D-Bus and backend-specific display tools |

Native development headers, pkg-config and a C toolchain are needed for desktop
builds. CLI-only builds keep GTK optional. The `v4_14` binding feature enables
accessibility announcements within the existing native-library floor. Versions and hashes
are recorded in `Cargo.toml` and `Cargo.lock`.

## Distribution boundary

The Rust bindings use MIT licensing; native GTK/libadwaita use LGPL-2.1-or-later.
The recorded decision covers system dynamic libraries for native installs. When
distributing portable AppImage bundles (`scripts/package_appimage.py`), required
LGPL/system and Cargo dependency notices are bundled under
`usr/share/doc/gamesetupadvisor/` inside the AppDir to preserve attribution and
license information; the MIT application license does not replace native obligations.

The target-lexicon exception is exact-version scoped. It does not broaden the
general Cargo allowlist or the separate fuzz exception. Run the existing dependency
checks for both graphs; do not infer approval from a successful build.

## Native verification

Python and GI/Atspi are development tools, not runtime dependencies of the Rust
desktop binary. Keep accessibility observation confined to owned processes and
private test sessions. Native Wayland, headless Wayland and isolated X11 results
must remain distinguishable; Xvfb validates only X11.

The native driver supports private headless KWin (`kwin_wayland --virtual`) for
Wayland checks without host desktop windows. It remains opt-in and is not part of
the shared CI gate. Keyboard and screen-reader acceptance are separate work.
Distro executables retain their own licenses; none of their implementation is
copied or bundled into the application.

See [development](development.md) for current commands and testing courtesy, and
[Roadmap](../ROADMAP.md) for product direction and milestones.
