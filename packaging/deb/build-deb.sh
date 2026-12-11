#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APP_ID="io.github.p1tcode.GameSetupAdvisor"
BINARY_DIR="${ROOT}/target/release"
OUTPUT_DIR="${ROOT}/target/dist"
VERSION=""

usage() {
  cat <<EOF
Usage: $(basename "$0") [--binary-dir DIR] [--output-dir DIR] [--version VER]

Packages a Debian/Ubuntu .deb archive from prebuilt release binaries.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --binary-dir)
      BINARY_DIR="$2"
      shift 2
      ;;
    --output-dir)
      OUTPUT_DIR="$2"
      shift 2
      ;;
    --version)
      VERSION="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [[ -z "${VERSION}" ]]; then
  VERSION="$(python3 -c 'import pathlib, sys, tomllib; print(tomllib.loads(pathlib.Path(sys.argv[1]).read_text())["package"]["version"])' "${ROOT}/Cargo.toml")"
fi

if ! command -v dpkg-deb >/dev/null 2>&1; then
  echo "dpkg-deb is required to build a .deb package" >&2
  exit 1
fi

ARCH="$(dpkg --print-architecture 2>/dev/null || true)"
if [[ -z "${ARCH}" ]]; then
  case "$(uname -m)" in
    x86_64) ARCH="amd64" ;;
    aarch64) ARCH="arm64" ;;
    *) echo "Unsupported architecture: $(uname -m)" >&2; exit 1 ;;
  esac
fi

for bin in gsadvisor-desktop gsadvisor gsa-run; do
  if [[ ! -x "${BINARY_DIR}/${bin}" ]]; then
    echo "Missing executable release binary: ${BINARY_DIR}/${bin}" >&2
    exit 1
  fi
done

STAGE="$(mktemp -d)"
trap 'rm -rf "${STAGE}"' EXIT

PKG_ROOT="${STAGE}/pkg"
mkdir -p "${PKG_ROOT}/DEBIAN" \
  "${PKG_ROOT}/usr/bin" \
  "${PKG_ROOT}/usr/share/applications" \
  "${PKG_ROOT}/usr/share/metainfo" \
  "${PKG_ROOT}/usr/share/icons/hicolor/scalable/apps" \
  "${PKG_ROOT}/usr/share/icons/hicolor/symbolic/apps" \
  "${PKG_ROOT}/usr/share/doc/gamesetupadvisor"

install -m755 "${BINARY_DIR}/gsadvisor-desktop" "${PKG_ROOT}/usr/bin/gsadvisor-desktop"
install -m755 "${BINARY_DIR}/gsadvisor" "${PKG_ROOT}/usr/bin/gsadvisor"
install -m755 "${BINARY_DIR}/gsa-run" "${PKG_ROOT}/usr/bin/gsa-run"

DESKTOP_FILE="${PKG_ROOT}/usr/share/applications/${APP_ID}.desktop"
sed 's|Exec=@EXEC@|Exec=gsadvisor-desktop|' \
  "${ROOT}/data/applications/${APP_ID}.desktop.in" > "${DESKTOP_FILE}"
chmod 644 "${DESKTOP_FILE}"
if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate "${DESKTOP_FILE}"
fi

install -m644 "${ROOT}/data/metainfo/${APP_ID}.metainfo.xml" \
  "${PKG_ROOT}/usr/share/metainfo/${APP_ID}.metainfo.xml"
if command -v appstreamcli >/dev/null 2>&1; then
  appstreamcli validate --no-net "${PKG_ROOT}/usr/share/metainfo/${APP_ID}.metainfo.xml"
fi

install -m644 "${ROOT}/data/icons/${APP_ID}.svg" \
  "${PKG_ROOT}/usr/share/icons/hicolor/scalable/apps/${APP_ID}.svg"
install -m644 "${ROOT}/data/icons/${APP_ID}-symbolic.svg" \
  "${PKG_ROOT}/usr/share/icons/hicolor/symbolic/apps/${APP_ID}-symbolic.svg"
for size in 64 128 256 512; do
  mkdir -p "${PKG_ROOT}/usr/share/icons/hicolor/${size}x${size}/apps"
  install -m644 "${ROOT}/data/icons/${size}x${size}/${APP_ID}.png" \
    "${PKG_ROOT}/usr/share/icons/hicolor/${size}x${size}/apps/${APP_ID}.png"
done

install -m644 "${ROOT}/LICENSE" "${PKG_ROOT}/usr/share/doc/gamesetupadvisor/copyright"

INSTALLED_SIZE="$(du -sk "${PKG_ROOT}/usr" | awk '{print $1}')"
sed -e "s|@VERSION@|${VERSION}|g" \
    -e "s|@ARCH@|${ARCH}|g" \
    -e "s|@INSTALLED_SIZE@|${INSTALLED_SIZE}|g" \
    "${ROOT}/packaging/deb/control.in" > "${PKG_ROOT}/DEBIAN/control"

mkdir -p "${OUTPUT_DIR}"
OUT_DEB="${OUTPUT_DIR}/gamesetupadvisor_${VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "${PKG_ROOT}" "${OUT_DEB}"
(cd "${OUTPUT_DIR}" && sha256sum "$(basename "${OUT_DEB}")" > "$(basename "${OUT_DEB}").sha256")
echo "Created ${OUT_DEB}"
