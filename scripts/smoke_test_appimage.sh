#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "Usage: $0 <path-to-AppImage>" >&2
  exit 2
fi

APPIMAGE="$(realpath "$1")"
SMOKE_DIR="$(mktemp -d)"
trap 'rm -rf "${SMOKE_DIR}"' EXIT

(cd "${SMOKE_DIR}" && "${APPIMAGE}" --appimage-extract > /dev/null)
APPDIR="${SMOKE_DIR}/squashfs-root"

"${APPDIR}/share/gamesetupadvisor/gsa-run" --version

mkdir -p \
  "${SMOKE_DIR}/home" \
  "${SMOKE_DIR}/config" \
  "${SMOKE_DIR}/data" \
  "${SMOKE_DIR}/state" \
  "${SMOKE_DIR}/cache" \
  "${SMOKE_DIR}/runtime"
chmod 700 "${SMOKE_DIR}/runtime"

GUI_LOG="${SMOKE_DIR}/gui-smoke.log"

# Launch without external GSK_RENDERER / GDK_DISABLE overrides so the default
# GPU/EGL/GLES host-driver path (via cross-libc-dlopen) is exercised end-to-end.
env -u GSK_RENDERER -u GDK_DISABLE -u GDK_DEBUG -u WAYLAND_DISPLAY \
  HOME="${SMOKE_DIR}/home" \
  XDG_CONFIG_HOME="${SMOKE_DIR}/config" \
  XDG_DATA_HOME="${SMOKE_DIR}/data" \
  XDG_STATE_HOME="${SMOKE_DIR}/state" \
  XDG_CACHE_HOME="${SMOKE_DIR}/cache" \
  XDG_RUNTIME_DIR="${SMOKE_DIR}/runtime" \
  xvfb-run -a -s "-screen 0 1280x900x24 +extension GLX +extension RANDR +render -nolisten tcp" \
  bash -euo pipefail -c '
    "$1" > "$2" 2>&1 &
    APP_PID=$!
    READY=0
    for _ in $(seq 1 30); do
      if ! kill -0 "${APP_PID}" 2>/dev/null; then
        break
      fi
      if grep -q "GSA_DISPLAY_BACKEND=x11" "$2"; then
        READY=1
        sleep 1
        break
      fi
      sleep 0.5
    done
    if [ "${READY}" -ne 1 ] || ! kill -0 "${APP_PID}" 2>/dev/null; then
      cat "$2" >&2
      kill -TERM "${APP_PID}" 2>/dev/null || true
      wait "${APP_PID}" 2>/dev/null || true
      echo "--- Retrying with CROSS_LIBC_DLOPEN_DEBUG=1 for diagnostics ---" >&2
      timeout -k 2 5 env CROSS_LIBC_DLOPEN_DEBUG=1 "$1" >&2 || true
      exit 1
    fi
    kill -TERM "${APP_PID}" 2>/dev/null || true
    wait "${APP_PID}" 2>/dev/null || true
  ' _ "${APPDIR}/AppRun" "${GUI_LOG}"

if grep -Eq "dl-lookup|Inconsistency detected by ld\.so|wl_fixes_interface|Gtk-CRITICAL|Adwaita-CRITICAL|GLib-GObject-CRITICAL|GLib-CRITICAL|Gdk-CRITICAL|Pango-CRITICAL|Desktop panic" "${GUI_LOG}"; then
  cat "${GUI_LOG}" >&2
  exit 1
fi
