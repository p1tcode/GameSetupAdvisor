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
      if [[ $# -lt 2 ]]; then
        echo "Missing argument for $1" >&2
        usage >&2
        exit 2
      fi
      BINARY_DIR="$2"
      shift 2
      ;;
    --output-dir)
      if [[ $# -lt 2 ]]; then
        echo "Missing argument for $1" >&2
        usage >&2
        exit 2
      fi
      OUTPUT_DIR="$2"
      shift 2
      ;;
    --version)
      if [[ $# -lt 2 ]]; then
        echo "Missing argument for $1" >&2
        usage >&2
        exit 2
      fi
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

for bin in gsadvisor-desktop gsadvisor gsa-run; do
  if [[ ! -x "${BINARY_DIR}/${bin}" ]]; then
    echo "Missing executable release binary: ${BINARY_DIR}/${bin}" >&2
    exit 1
  fi
done

ARCH="$(python3 -I -B -c '
import importlib.util, pathlib, sys
spec = importlib.util.spec_from_file_location("package_common", pathlib.Path(sys.argv[1]) / "scripts/package_common.py")
common = importlib.util.module_from_spec(spec)
spec.loader.exec_module(common)
bin_dir = pathlib.Path(sys.argv[2])
arches = {common.read_elf_header(bin_dir / name) for name in common.BINARIES}
if len(arches) != 1:
    raise SystemExit(f"Release binaries have mismatched CPU architectures: {sorted(arches)}")
elf_arch = next(iter(arches))
deb_arch = {"x86_64": "amd64", "aarch64": "arm64"}.get(elf_arch)
if not deb_arch:
    raise SystemExit(f"Unsupported ELF architecture for .deb: {elf_arch}")
print(deb_arch)
' "${ROOT}" "${BINARY_DIR}")"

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
python3 -I -B "${ROOT}/scripts/package_common.py" \
  --write-licenses "${PKG_ROOT}/usr/share/doc/gamesetupadvisor/licenses" \
  --arch "${ARCH}"

derive_depends() {
  local shlibs_dir="${STAGE}/shlibs_work"
  local shlibs_out=""
  if command -v dpkg-shlibdeps >/dev/null 2>&1; then
    mkdir -p "${shlibs_dir}/debian"
    cat > "${shlibs_dir}/debian/control" <<'EOF'
Source: gamesetupadvisor

Package: gamesetupadvisor
Architecture: any
EOF
    shlibs_out="$(
      cd "${shlibs_dir}" && \
      LC_ALL=C dpkg-shlibdeps -O \
        -e"${PKG_ROOT}/usr/bin/gsadvisor-desktop" \
        -e"${PKG_ROOT}/usr/bin/gsadvisor" \
        -e"${PKG_ROOT}/usr/bin/gsa-run" 2>/dev/null \
      | sed -n 's/^shlibs:Depends=//p' | head -n1 || true
    )"
  fi
  if [[ -n "${shlibs_out}" ]]; then
    if [[ ", ${shlibs_out}," != *", hicolor-icon-theme,"* ]]; then
      shlibs_out="${shlibs_out}, hicolor-icon-theme"
    fi
    printf '%s\n' "${shlibs_out}"
    return 0
  fi

  local glibc_dep="libc6"
  if command -v readelf >/dev/null 2>&1; then
    local max_glibc
    max_glibc="$(
      python3 -I -B -c '
import os, re, subprocess, sys
versions = []
for binary in sys.argv[1:]:
    text = subprocess.check_output(
        ["readelf", "--dynamic", "--version-info", binary],
        text=True,
        env={**os.environ, "LC_ALL": "C"},
    )
    versions.extend(re.findall(r"\bGLIBC_([0-9]+\.[0-9]+(?:\.[0-9]+)?)\b", text))
if versions:
    print(max(set(versions), key=lambda v: tuple(map(int, v.split(".")))))
' "${PKG_ROOT}/usr/bin/gsadvisor-desktop" "${PKG_ROOT}/usr/bin/gsadvisor" "${PKG_ROOT}/usr/bin/gsa-run"
    )"
    if [[ -n "${max_glibc}" ]]; then
      glibc_dep="libc6 (>= ${max_glibc})"
    fi
  fi
  printf '%s, libgtk-4-1 (>= 4.14), libadwaita-1-0 (>= 1.5), hicolor-icon-theme\n' "${glibc_dep}"
}

DEPENDS="$(derive_depends)"

INSTALLED_SIZE="$(du -sk "${PKG_ROOT}/usr" | awk '{print $1}')"
python3 -I -B -c '
import pathlib, sys
src, dst, version, arch, depends, installed_size = sys.argv[1:7]
text = pathlib.Path(src).read_text(encoding="utf-8")
for key, value in (
    ("@VERSION@", version),
    ("@ARCH@", arch),
    ("@DEPENDS@", depends),
    ("@INSTALLED_SIZE@", installed_size),
):
    text = text.replace(key, value)
pathlib.Path(dst).write_text(text, encoding="utf-8")
' "${ROOT}/packaging/deb/control.in" "${PKG_ROOT}/DEBIAN/control" \
  "${VERSION}" "${ARCH}" "${DEPENDS}" "${INSTALLED_SIZE}"

mkdir -p "${OUTPUT_DIR}"
OUT_DEB="${OUTPUT_DIR}/gamesetupadvisor_${VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "${PKG_ROOT}" "${OUT_DEB}"
(cd "${OUTPUT_DIR}" && sha256sum "$(basename "${OUT_DEB}")" > "$(basename "${OUT_DEB}").sha256")
echo "Created ${OUT_DEB}"
