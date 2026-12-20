#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?expected edit-latency executable}")
hirsel=$(realpath "${2:?expected staged native hirsel}")
samples=${3:-5}
lsp=$(dirname "$hirsel")/toolchain/lsp
work=$(mktemp -d "$PWD/edit-latency.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cd "$work"
"$tool" fixture "$samples"
"$hirsel" lock . --offline
mkfifo requests
# Merge the server's trace and protocol at the writer so publication order is observable.
if ! "$lsp/hirsel-lsp" "$lsp/std@1/src" --stats <requests 2>&1 |
    "$tool" "$work" "$samples" >requests 2>observations; then
    cat observations >&2
    exit 1
fi
cat observations
