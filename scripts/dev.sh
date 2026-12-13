#!/bin/sh
# Quick development entry point. Full checks are an explicit, separate command.
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$project_root"

case "${1:-desktop}" in
    desktop)
        if [ "$#" -gt 0 ]; then shift; fi
        if [ "$#" -ne 0 ]; then
            echo "Desktop launch does not accept arguments." >&2
            exit 2
        fi
        if ! command -v pkg-config >/dev/null 2>&1; then
            echo "pkg-config is required to build the desktop app (gtk4 >= 4.14, libadwaita-1 >= 1.5)." >&2
            exit 1
        fi
        if ! pkg-config --atleast-version=4.14 gtk4 || ! pkg-config --atleast-version=1.5 libadwaita-1; then
            echo "Missing native desktop libraries: gtk4 >= 4.14 and libadwaita-1 >= 1.5 are required." >&2
            exit 1
        fi
        case "${CARGO_TARGET_DIR:-}" in
            "") bin_dir="$project_root/target/debug" ;;
            /*) bin_dir="$CARGO_TARGET_DIR/debug" ;;
            *) bin_dir="$project_root/$CARGO_TARGET_DIR/debug" ;;
        esac
        cargo build --locked -p gsa-run --bin gsa-run
        PATH="$bin_dir${PATH:+:$PATH}"
        export PATH
        exec cargo run --locked -p gsa-desktop --features desktop --bin gsadvisor-desktop
        ;;
    gsa-run)
        shift
        exec cargo run --locked -p gsa-run --bin gsa-run -- ${1+"$@"}
        ;;
    cli|--)
        shift
        ;;
    --help|-h)
        echo "Usage: scripts/dev.sh [desktop | cli [COMMAND...] | gsa-run [ARGS...]]"
        echo "No arguments: build desktop + gsa-run and launch gsadvisor-desktop."
        echo "Validation: python3 scripts/validate.py"
        exit 0
        ;;
esac
if [ "$#" -eq 0 ]; then
    set -- --help
fi

exec cargo run --locked -p gsa-cli --bin gsadvisor -- "$@"
