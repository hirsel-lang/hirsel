#!/usr/bin/env bash
set -euo pipefail
hirsel=$(realpath "${1:?native compiler}")
out=$(realpath -m "${2:?provider object}")
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
cp -RL "$root/compiler" .
(cd compiler && "$hirsel" build hirsel-runtime-build -o rt-build)
cp -RL "$root/runtime/hirsel-crash-model/"{native,host} .
compiler/rt-build --runtime-build --emit=obj native host >"$out"
