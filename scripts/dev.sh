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
        exec cargo run --locked --features desktop --bin gsadvisor-desktop
        ;;
    cli|--)
        shift
        ;;
    --help|-h)
        echo "Usage: scripts/dev.sh [desktop | cli [COMMAND...]]"
        echo "No arguments: launch the desktop. Validation: python3 scripts/validate.py"
        exit 0
        ;;
esac
if [ "$#" -eq 0 ]; then
    set -- --help
fi

exec cargo run --locked --bin gsadvisor -- "$@"
