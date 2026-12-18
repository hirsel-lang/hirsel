#!/bin/bash
set -euo pipefail

if [[ $# != 3 || $1 != --private-samples ]]; then
    echo "usage: $0 --private-samples WIRE_PROBE FLOOR_PROBE" >&2
    exit 2
fi
wire=$(realpath -e -- "$2")
floor=$(realpath -e -- "$3")
cd "$(dirname "$(readlink -f "$0")")/.."
export PYTHONDONTWRITEBYTECODE=1
exec python3 bench/sampling/check.py "$wire" "$floor"
