#!/usr/bin/env bash
set -euo pipefail
d=$(dirname "$0")
case $(cat "$d/target") in
    darwin-arm64) exec /usr/bin/clang-21 -B"$d/" -mmacosx-version-min=26.0 -nostdlib -F"$d" "$@";;
    linux-arm64) exec /usr/bin/aarch64-linux-gnu-gcc -B"$d/" "$@";;
    linux-x86_64) exec /usr/bin/gcc -B"$d/" "$@";;
esac
