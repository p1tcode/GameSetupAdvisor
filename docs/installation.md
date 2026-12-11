# Installation

GameSetupAdvisor is distributed as a Flatpak, portable x86_64 AppImage, native distro packages (AUR, Fedora COPR, `.deb`), and source builds.

## Flatpak (Recommended for Immutable / SteamOS / Bazzite)

Packaging manifests live under `packaging/flatpak/` (`io.github.p1tcode.GameSetupAdvisor`).

- Uses the `org.gnome.Platform` runtime (GTK 4.14+ / libadwaita 1.5+) with scoped read-only launcher permissions and XDG portals for custom game directories.
- Because `gsa-run` executes outside the app's UI window when launched by Steam/Lutris/Heroic, the Flatpak bridge supports running `gsa-run` via `GSA_CONFIG_DIR` or a persistent `~/.local/bin/gsa-run` host wrapper when enabled.

## Portable AppImage (`x86_64`)

Download `GameSetupAdvisor-<version>-linux-x86_64.AppImage` and its `.sha256` sidecar from [GitHub Releases](https://github.com/p1tcode/GameSetupAdvisor/releases):

```sh
sha256sum -c GameSetupAdvisor-*-linux-x86_64.AppImage.sha256
chmod +x GameSetupAdvisor-*-linux-x86_64.AppImage
./GameSetupAdvisor-*-linux-x86_64.AppImage
```

When you save a profile or enable `gsa-run` inside the AppImage, GameSetupAdvisor syncs a persistent `gsa-run` binary to `~/.local/bin/gsa-run` so your launchers keep working after you close the AppImage. Bundled LGPL and Cargo dependency license notices are included under `usr/share/doc/gamesetupadvisor/` inside the AppImage.

## Distro Packages

Packaging definitions are maintained in `packaging/`:

- **Arch Linux / CachyOS (AUR):** `packaging/aur/PKGBUILD` (source build) and `packaging/aur/gamesetupadvisor-bin.PKGBUILD` (prebuilt release).
- **Fedora / Nobara (COPR / RPM):** `packaging/rpm/gamesetupadvisor.spec`.
- **Debian / Ubuntu (`.deb`):** `packaging/deb/build-deb.sh` and `packaging/deb/control.in`.

## Building from Source

### System Prerequisites

| Distribution | Command to install build & desktop prerequisites |
| --- | --- |
| **Debian / Ubuntu (24.04+)** | `sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev desktop-file-utils appstream` |
| **Fedora (41+)** | `sudo dnf install gcc pkgconf-pkg-config gtk4-devel libadwaita-devel desktop-file-utils appstream` |
| **Arch Linux / CachyOS** | `sudo pacman -S --needed base-devel pkgconf gtk4 libadwaita desktop-file-utils appstream` |

For headless CLI-only builds (`--no-default-features`), GTK4 and libadwaita development libraries are not required — only a C toolchain, `pkg-config`, and Rust **1.88+** (`rust-toolchain.toml` pins `1.99.1`).

### Build & Local User Install

```sh
git clone https://github.com/p1tcode/GameSetupAdvisor.git
cd GameSetupAdvisor

# Install release binaries (gsadvisor-desktop, gsadvisor, gsa-run), desktop entry, and icons to ~/.local
python3 scripts/install_desktop.py
```

To run directly from the checkout without installing:

```sh
./scripts/dev.sh            # Launches Desktop UI
./scripts/dev.sh cli --help # Runs gsadvisor CLI
```

To build only the headless CLI and launch wrapper:

```sh
cargo build --locked --no-default-features -p gsa-cli -p gsa-run
```

To uninstall a local user install (keeps your saved profiles and snapshots):

```sh
python3 scripts/install_desktop.py --uninstall
```
