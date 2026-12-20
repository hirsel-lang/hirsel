#!/usr/bin/env bash
set -euo pipefail
out=$(realpath -m "${1:?output launcher-shell}")
builder=$(realpath "${2:?hirsel-runtime-build}")
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
bash runtime/hirsel-launcher-shell/build.sh "$builder" linux-x86_64 "$work"
install -m500 "$work/linux-x86_64" "$out"
mv "$work/linux-x86_64.map" "$out.map"
