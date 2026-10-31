#!/bin/sh
# Validate the project, then start the CLI with any supplied arguments.
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$project_root"

python3 scripts/validate.py

if [ "${1:-}" = "--" ]; then
    shift
fi
if [ "$#" -eq 0 ]; then
    set -- --help
fi

exec cargo run --locked --bin gamesetupadvisor -- "$@"
