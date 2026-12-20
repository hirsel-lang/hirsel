#!/usr/bin/env bash
set -euo pipefail
builder=$(realpath "${1:?pass hirsel-runtime-build}")
out=$(realpath "${2:?pass a directory with linked host fixtures}")
t=${3:?pass linux-x86_64 or linux-arm64}
shift 3
cd "$(dirname "$0")/.."
sed -n '/^struct Reply /p; /^pub fn hirsel_core_.* -> Reply noalloc {/s/^pub fn \(.*\) {/extern fn \1/p' \
    native/*.hirsel linux/*.hirsel >"$out/imports"
cc=gcc
if [[ $t == linux-arm64 ]]; then cc=aarch64-linux-gnu-gcc; fi
cat "$out/imports" tests/slots.hirsel |
    "$builder" --runtime-build --target="$t" --emit=obj >"$out/$t.laws.o"
test "$(llvm-nm -u "$out/$t.laws.o" | wc -l)" = 31
"$cc" -std=gnu17 -Wall -Wextra -Werror -static -DHARNESS tests/consumer.c tests/units.c entry.S \
    "$out/host/$t.o" "$out/host/$t.host.o" "$out/host/$t.hybrid.o" "$out/$t.laws.o" \
    "$out/host/$t.runtime.a" "$@" -o "$out/$t.consumer"
