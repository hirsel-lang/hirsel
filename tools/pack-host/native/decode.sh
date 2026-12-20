#!/usr/bin/env bash
# Build the closed Hirsel guest evaluator and its independent FORM entry.
set -euo pipefail
cd "$(dirname "$0")/.."
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
target=${1:-x86_64-unknown-linux-gnu}
out=${2:-.build}
prefix=${3:-}
source_commit=393fe6973673e474d962f101a0bd6185a92e8ca9
dir=$(mktemp -d "$PWD/.build/decode.XXXXXXXX")
trap 'rm -rf -- "$dir"' EXIT
git -C ../.. archive "$source_commit" core/core core/std compiler/{hirsel-guest-eval,hirsel-source} \
    crates/hirsel-core-rt/src/data_decode/entry.c | tar -x -C "$dir"
echo 'pkg_v1.Workspace(members:["hirsel-guest-eval","hirsel-source"])' >"$dir/compiler/hirsel.hcfg"
obj=hirsel_data_decode_component.o
lib=libhirsel_data_decode_component.a
"$H" --emit-closed-component "$dir/compiler/hirsel-guest-eval" --emit module --backend cranelift \
    --target "$target" --source-core --source-std --libraries "$dir/core" \
    --store "$HOME/.cache/hirsel/store" -o "$dir/$obj"
ar rcsD "$dir/$lib" "$dir/$obj"
# The CLI checks the operation table and both digests before each link.
{
    printf HDWseal1
    printf '%s' e2243e4dbf0ff56ccf1bd2ea57aaea61be35e6bb51e43944aa4095fea36b2b81 | xxd -r -p
    sha256sum "$dir/$obj" "$dir/$lib" | cut -d' ' -f1 | xxd -r -p
} >"$dir/seal"
if [[ $target == aarch64-apple-darwin ]]; then
    bytes=$(od -An -v -tu1 "$dir/seal" | xargs | tr ' ' ',')
    sed "s/\"HDWseal1\"/{$bytes}/" "$dir/crates/hirsel-core-rt/src/data_decode/entry.c" >"$dir/entry.c"
    clang-21 --target=arm64-apple-macos11 -fno-autolink -Wall -Wextra -Werror -O2 -c "$dir/entry.c" -o "$out/entry.c.pic.o"
else
    "${prefix}gcc" -Wall -Wextra -Werror -fPIC -O2 -fdata-sections -c "$dir/crates/hirsel-core-rt/src/data_decode/entry.c" \
        -o "$dir/entry.c.pic.o"
    "${prefix}objcopy" --update-section .rodata.seal="$dir/seal" "$dir/entry.c.pic.o" "$out/entry.c.pic.o"
fi
cp "$dir/$lib" "$out/"
