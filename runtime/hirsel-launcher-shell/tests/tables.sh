#!/usr/bin/env bash
set -euo pipefail
out=$1
gcc -Wall -Wextra -Werror tests/symbols.c -o "$out/symbols"
{
    printf '%s\n' pool_address entry_address compiler_identity
    sed -nE '/^    let specs:/,/^    \]$/s/^        \([012], "([a-z_]+)", (true|false)\),$/hirsel_core_\1/p' ../../tools/self-hosting/prepared_link.hirsel
} >"$out/order"
for t in linux-x86_64 linux-arm64 darwin-arm64; do
    llvm-nm "$out/host/$t" >"$out/$t.nm"
    "$out/symbols" "$out/$t.nm" <"$out/order" >"$out/host/$t.symbols"
done
