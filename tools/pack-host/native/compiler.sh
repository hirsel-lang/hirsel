#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
mkdir -p tools/pack-host/.build
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
git archive 23b6f28e compiler | tar -x -C "$stage"
cd "$stage/compiler"
sed -i '/^        "hirsel-/ { /"hirsel-\(packed-place\|code-admission\|compiler\|source\|unicode-text\|guest-eval\|registry-check\|read-source\)"/!d; }' hirsel.hcfg
"${HIRSEL:-$HOME/.hirsel/bin/hirsel}" lock --offline
"$HOME/.cache/hirsel/self-host/hirsel" build hirsel-packed-place --backend cranelift -o packed-place
install -m 500 packed-place "$OLDPWD/tools/pack-host/.build/packed-place"
