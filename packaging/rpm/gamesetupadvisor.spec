# Template spec for Fedora / COPR builds.
# Offline mock/COPR builds without network access must additionally supply a
# vendored crates tarball (`cargo vendor`) and `.cargo/config.toml` pointing
# crates.io to the vendor directory before running `cargo build --locked --offline`.
Name:           gamesetupadvisor
Version:        0.2.10
Release:        1%{?dist}
Summary:        Read-only Linux game setup advisor and launch profile manager

License:        MIT
URL:            https://github.com/p1tcode/GameSetupAdvisor
Source0:        %{url}/archive/refs/tags/v%{version}.tar.gz

ExclusiveArch:  x86_64 aarch64

BuildRequires:  cargo >= 1.92
BuildRequires:  rust >= 1.92
BuildRequires:  python3
BuildRequires:  pkgconfig(gtk4) >= 4.14
BuildRequires:  pkgconfig(libadwaita-1) >= 1.5
BuildRequires:  desktop-file-utils
BuildRequires:  appstream

Requires:       gtk4 >= 4.14
Requires:       libadwaita >= 1.5
Requires:       hicolor-icon-theme
Recommends:     gamescope
Recommends:     vulkan-tools

%description
Understand each game's saved settings, launcher profiles across Steam, Lutris,
Heroic, Faugus, Bottles, and itch.io, and installed graphics or compatibility
components. Assessments and inspection are strictly read-only, while opt-in
gsa-run launch profiles provide reversible, backup-protected tweaks and
Gamescope settings.

%prep
%autosetup -n GameSetupAdvisor-%{version}

%build
cargo build --locked --release --workspace --all-features \
  --bin gsadvisor-desktop --bin gsadvisor --bin gsa-run

%install
install -Dm755 target/release/gsadvisor-desktop %{buildroot}%{_bindir}/gsadvisor-desktop
install -Dm755 target/release/gsadvisor %{buildroot}%{_bindir}/gsadvisor
install -Dm755 target/release/gsa-run %{buildroot}%{_bindir}/gsa-run

sed 's|Exec=@EXEC@|Exec=gsadvisor-desktop|' \
  data/applications/io.github.p1tcode.GameSetupAdvisor.desktop.in > io.github.p1tcode.GameSetupAdvisor.desktop
install -Dm644 io.github.p1tcode.GameSetupAdvisor.desktop \
  %{buildroot}%{_datadir}/applications/io.github.p1tcode.GameSetupAdvisor.desktop
install -Dm644 data/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml \
  %{buildroot}%{_metainfodir}/io.github.p1tcode.GameSetupAdvisor.metainfo.xml
install -Dm644 data/icons/io.github.p1tcode.GameSetupAdvisor.svg \
  %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/io.github.p1tcode.GameSetupAdvisor.svg
install -Dm644 data/icons/io.github.p1tcode.GameSetupAdvisor-symbolic.svg \
  %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/io.github.p1tcode.GameSetupAdvisor-symbolic.svg
for size in 64 128 256 512; do
  install -Dm644 "data/icons/${size}x${size}/io.github.p1tcode.GameSetupAdvisor.png" \
    "%{buildroot}%{_datadir}/icons/hicolor/${size}x${size}/apps/io.github.p1tcode.GameSetupAdvisor.png"
done
python3 -I -B scripts/package_common.py \
  --write-licenses "%{buildroot}%{_licensedir}/%{name}/cargo"

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/io.github.p1tcode.GameSetupAdvisor.desktop
appstreamcli validate --no-net %{buildroot}%{_metainfodir}/io.github.p1tcode.GameSetupAdvisor.metainfo.xml

%files
%license LICENSE
%{_licensedir}/%{name}/cargo
%doc README.md
%{_bindir}/gsadvisor-desktop
%{_bindir}/gsadvisor
%{_bindir}/gsa-run
%{_datadir}/applications/io.github.p1tcode.GameSetupAdvisor.desktop
%{_metainfodir}/io.github.p1tcode.GameSetupAdvisor.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/io.github.p1tcode.GameSetupAdvisor.svg
%{_datadir}/icons/hicolor/symbolic/apps/io.github.p1tcode.GameSetupAdvisor-symbolic.svg
%{_datadir}/icons/hicolor/64x64/apps/io.github.p1tcode.GameSetupAdvisor.png
%{_datadir}/icons/hicolor/128x128/apps/io.github.p1tcode.GameSetupAdvisor.png
%{_datadir}/icons/hicolor/256x256/apps/io.github.p1tcode.GameSetupAdvisor.png
%{_datadir}/icons/hicolor/512x512/apps/io.github.p1tcode.GameSetupAdvisor.png

%changelog
* Fri Jan 01 2027 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.10-1
- Release 0.2.10: Raise mod remediation streaming hash limit to 512 MiB for large upscaler DLLs and retire the Bodycam DLSS Frame Generation crash rule after Bodycam v0.9.3 (UE 5.7)

* Sun Dec 20 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.9-1
- Release 0.2.9: Support sharded Steam appinfo v42 and harden Proton/runtime support-tool filtering, refresh discovery before Assess all, and reconcile the library list in place without blinking

* Sat Dec 19 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.8-1
- Release 0.2.8: Expand knowledge catalog to 82 rules and 106 allowlisted tweaks, add Compact/List library views, offline host/Flatpak/prefix collectors, direct Gamescope advice staging, gsa-actions crate extraction, and full CLI parity

* Wed Dec 16 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.7-1
- Release 0.2.7: Surface external GOverlay/launcher sources and multi-source overlaps/conflicts on Advice cards, scope Proton upscaler upgrades per-game with explicit removal reasons, and harden desktop state management and async guards

* Wed Dec 16 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.6-1
- Release 0.2.6: Un-shadow per-game overrides when applying Global defaults, filter Keep baseline items out of Quick Apply / Stage all, separate Recommended Manual Changes without disabled Stage buttons, and add Open Gamescope shortcut

* Tue Dec 15 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.5-1
- Release 0.2.5: Add Bodycam DLSS Frame Gen crash advice and Game-specific advice pill, detect and clear Lutris blank prefix_command shadowing, unify Anti-Cheat Mod Conflict card, and fix desktop UI audit blocking/state/modal issues

* Mon Dec 14 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.4-1
- Release 0.2.4: Restore GPU-accelerated GTK4 rendering in the portable AppImage by building quick-sharun in archlinux:latest with USE_HOST_DRIVERS=1 and smoke-testing across Ubuntu 24.04, Fedora 41, and Arch Linux

* Mon Dec 14 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.3-1
- Release 0.2.3: Fix portable AppImage startup on Arch/CachyOS (export GDK_DISABLE=gl,vulkan alongside GSK_RENDERER=cairo) and add rolling Arch Linux container smoke test in Release CI

* Sun Dec 13 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.2-1
- Release 0.2.2: Harden gsa-run upgrades, write-ahead mod quarantine, snapshot caching, and release CI; polish desktop readability, mod conflict guidance, and Discovery coverage modal

* Sun Dec 13 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.1-1
- Release 0.2.1: Fix portable AppImage startup across newer Wayland/Mesa distros

* Sat Dec 12 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.2.0-1
- Release 0.2.0: 10-crate workspace, Left Navigation Rail 4-tab desktop UI, declarative Rule DSL, Bottles/itch.io/Snap/Steam non-Steam support, and CLI parity

* Fri Dec 05 2026 GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues> - 0.1.0-1
- Initial Fedora COPR package
