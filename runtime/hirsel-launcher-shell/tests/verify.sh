#!/usr/bin/env bash
set -euo pipefail
builder=$(realpath "${1:?pass hirsel-runtime-build}")
stage=$(realpath "${2:?pass a trusted staged x86-64 hirsel}")
mkdir -p "${3:?pass a scratch directory}"
out=$(mktemp -d "$(realpath "$3")/launcher.XXXXXX")
echo "Launcher verification in $out"
cd "$(dirname "$0")/.."
for t in linux-x86_64 linux-arm64 darwin-arm64; do
    bash build.sh "$builder" "$t" "$out/host"
done
bash tests/tables.sh "$out"
mkdir "$out/bind" "$out/hello" "$out/toolchain"
cp tests/hirsel.hcfg.in "$out/bind/hirsel.hcfg"
cp tests/{bind.hirsel,laws.hirsel} "$out/bind"
sed '/^fn es_sort_sym_keys/,$d' ../../tools/self-hosting/prepared_launcher_bind.hirsel >"$out/bind/binder.hirsel"
cp "$(dirname "$stage")"/toolchain/{descriptor,shell,empty-shell,empty-shell.descriptor,*.capture,*.sha256} "$out/toolchain"
gcc -Wall -Wextra -Werror tests/component.c -o "$out/component"
(
    cd "$out"
    "$stage" lock bind
    "$stage" build bind -o binder
    ./component "$stage" host/linux-x86_64 | ./binder > hirsel
    chmod 700 hirsel
)
bash tests/smoke.sh "$out/hirsel" "$out"
bash tests/slots.sh "$builder" "$out" linux-x86_64
bash tests/slots.sh "$builder" "$out" linux-arm64
