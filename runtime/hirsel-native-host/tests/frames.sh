#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp main.hirsel ../../../compiler/hirsel-packed-place/{hirsel_mod,hirsel_mod_binding,rows}.hirsel "$work"
cp hirsel.hcfg.in "$work/hirsel.hcfg"
cd "$work"
H=${HIRSEL:-$HOME/.cache/hirsel/self-host/hirsel}
"$H" lock . --offline
"$H" build . --frozen -o emit
./emit
