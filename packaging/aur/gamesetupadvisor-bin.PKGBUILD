# PACKAGING TEMPLATE: Replace `sha256sums` with the published
# GameSetupAdvisor-$pkgver-linux-x86_64.tar.gz.sha256 digest before publishing to AUR.
# Maintainer: GameSetupAdvisor contributors <https://github.com/p1tcode/GameSetupAdvisor/issues>
pkgname=gamesetupadvisor-bin
pkgver=0.2.10
pkgrel=1
pkgdesc="Read-only, per-game Linux setup advisor with reversible gsa-run launch profiles (prebuilt binary)"
arch=('x86_64')
url="https://github.com/p1tcode/GameSetupAdvisor"
license=('MIT')
depends=('gtk4' 'libadwaita' 'glibc' 'gcc-libs' 'hicolor-icon-theme')
optdepends=(
  'gamescope: micro-compositor profile execution'
  'gamemode: game-performance and gamemoderun wrapper support'
  'mangohud: performance overlay wrapper support'
  'vulkan-tools: vulkaninfo GPU capability detection'
)
provides=('gamesetupadvisor')
conflicts=('gamesetupadvisor')
source=(
  "GameSetupAdvisor-$pkgver-linux-x86_64.tar.gz::$url/releases/download/v$pkgver/GameSetupAdvisor-$pkgver-linux-x86_64.tar.gz"
)
# Replace with the published GameSetupAdvisor-$pkgver-linux-x86_64.tar.gz.sha256 digest before publishing to AUR; never use 'SKIP'.
sha256sums=('REPLACE_WITH_RELEASE_TARBALL_SHA256')

package() {
  local root="$srcdir/GameSetupAdvisor-$pkgver-linux-x86_64"

  install -Dm755 "$root/bin/gsadvisor-desktop" "$pkgdir/usr/bin/gsadvisor-desktop"
  install -Dm755 "$root/bin/gsadvisor" "$pkgdir/usr/bin/gsadvisor"
  install -Dm755 "$root/bin/gsa-run" "$pkgdir/usr/bin/gsa-run"

  sed 's|Exec=@EXEC@|Exec=gsadvisor-desktop|' \
    "$root/data/applications/io.github.p1tcode.GameSetupAdvisor.desktop.in" > "$srcdir/io.github.p1tcode.GameSetupAdvisor.desktop"
  install -Dm644 "$srcdir/io.github.p1tcode.GameSetupAdvisor.desktop" \
    "$pkgdir/usr/share/applications/io.github.p1tcode.GameSetupAdvisor.desktop"
  install -Dm644 "$root/data/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml" \
    "$pkgdir/usr/share/metainfo/io.github.p1tcode.GameSetupAdvisor.metainfo.xml"
  install -Dm644 "$root/data/icons/io.github.p1tcode.GameSetupAdvisor.svg" \
    "$pkgdir/usr/share/icons/hicolor/scalable/apps/io.github.p1tcode.GameSetupAdvisor.svg"
  install -Dm644 "$root/data/icons/io.github.p1tcode.GameSetupAdvisor-symbolic.svg" \
    "$pkgdir/usr/share/icons/hicolor/symbolic/apps/io.github.p1tcode.GameSetupAdvisor-symbolic.svg"
  for size in 64 128 256 512; do
    install -Dm644 "$root/data/icons/${size}x${size}/io.github.p1tcode.GameSetupAdvisor.png" \
      "$pkgdir/usr/share/icons/hicolor/${size}x${size}/apps/io.github.p1tcode.GameSetupAdvisor.png"
  done

  install -Dm644 "$root/LICENSE" "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
  if [ -d "$root/licenses" ]; then
    install -d "$pkgdir/usr/share/licenses/$pkgname/cargo"
    cp -r "$root/licenses/." "$pkgdir/usr/share/licenses/$pkgname/cargo/"
  fi
}
