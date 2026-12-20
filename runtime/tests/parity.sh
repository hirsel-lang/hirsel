#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?pass rt-build}")
out=$(realpath "${2:?pass archive directory}")
direct=
if [[ -n ${3:-} ]]; then direct=$(realpath "$3"); fi
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
source tests/workspace.sh
stage_runtime_workspace
source tests/static.sh
static_checks
gcc -std=c11 -O2 -Wall -Wextra -Werror -static -pthread -Wl,-z,noexecstack -Iinclude \
    tests/format36.c tests/replay.c hirsel-core-rt/tests/native.c "$out/libhirsel_rt_linux_x86_64.a" -o "$out/format36"
(cd "$work" && "$out/format36")
(cd "$work/runtime" && "${HIRSEL:-$HOME/.hirsel/bin/hirsel}" build hirsel-core-rt/tests/reader \
    --locked --libraries "$libraries" -o tape-reader)
(cd "$work" && ./runtime/tape-reader)
echo "Checked Format 36 block re-encoding, task graph, final cells and SHA-256 traces passed"
