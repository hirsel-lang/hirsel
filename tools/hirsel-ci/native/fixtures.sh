#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
builder=$(realpath "${RT_BUILD:?pass the runtime builder}")
inputs=$(realpath "${1:?pass the CI input directory}")
mkdir "$inputs/macho" "$inputs/launcher"
"$builder" --runtime-build --target=darwin-arm64 --emit=archive runtime/hirsel-rt-host-darwin \
    > "$inputs/macho/libhirsel_rt_darwin_arm64.a"
printf '.text\n.globl _entry\n_entry:\n  b _external\n' |
    llvm-mc-21 -triple=arm64-apple-macos11 -filetype=obj -o "$inputs/macho/reference.o"
bash runtime/hirsel-launcher-shell/build.sh "$builder" --fixtures "$inputs/launcher"
