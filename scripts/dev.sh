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
        case "${CARGO_TARGET_DIR:-}" in
            "") bin_dir="$project_root/target/debug" ;;
            /*) bin_dir="$CARGO_TARGET_DIR/debug" ;;
            *) bin_dir="$project_root/$CARGO_TARGET_DIR/debug" ;;
        esac
        cargo build --locked --features desktop --bin gsadvisor-desktop --bin gsa-run
        PATH="$bin_dir${PATH:+:$PATH}"
        export PATH
        exec cargo run --locked --features desktop --bin gsadvisor-desktop
        ;;
    gsa-run)
        shift
        exec cargo run --locked --bin gsa-run -- ${1+"$@"}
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

exec cargo run --locked --bin gsadvisor -- "$@"
