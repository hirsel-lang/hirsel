#!/usr/bin/env bash
set -euo pipefail
tool=${1:?pass the path to rt-build}
tool=$(realpath "$tool")
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$tool" --runtime-build --emit=archive bare native >"$work/tls.a"
if nm -u "$work/tls.a" | grep -q ' U '; then
    echo "unexpected runtime import" >&2
    exit 1
fi
read -ra ssl_flags <<<"$(pkg-config --cflags --libs openssl)"
flags=(-std=c11 -O2 -Wall -Wextra -Werror -Inative)
cc "${flags[@]}" tests/bare.c "$work/tls.a" -l:libxxhash.so.0 "${ssl_flags[@]}" -o "$work/bare"
"$work/bare"
for name in crypto tls; do
    cc "${flags[@]}" "tests/$name.c" native/crypto.c native/tls.c "$work/tls.a" "${ssl_flags[@]}" -o "$work/$name"
    "$work/$name"
done
cc "${flags[@]}" tests/roots.c native/roots.c "${ssl_flags[@]}" -o "$work/roots"
"$work/roots"
