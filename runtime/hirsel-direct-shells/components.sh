#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(dirname "$(realpath "$0")")
out=$(realpath "$1")
builder=$(realpath "$2")
lld=$(realpath -s "$3")
arch=$4
tls=$(realpath "${5:-$here/../hirsel-rt-tls}")
cd "$here"
cat platform/core-process.hirsel core/imports.inc core/services/*.hirsel core/*.hirsel > "$out/core.hirsel"
cat platform/base.hirsel kernel/base/*.hirsel kernel/imports.inc kernel/*.hirsel "arch/$arch/isa.hirsel" kernel/scheduled/*.hirsel > "$out/kernel.hirsel"
cat platform/host/*.hirsel platform/reactor/*.hirsel platform/tls/*.hirsel "$tls"/pq/keccak*.hirsel "$tls"/mldsa/*.hirsel > "$out/platform.hirsel"
cat platform/adapters.hirsel platform/volume.hirsel "arch/$arch/files.hirsel" adapters/*.hirsel bare/imports.inc bare/*.hirsel > "$out/capabilities.hirsel"
cd "$out"
for unit in core kernel platform capabilities; do
    "$builder" --runtime-build --emit=obj --target="linux-${arch/aarch64/arm64}" < "$unit.hirsel" > "$unit.o"
done
"$lld" -r kernel.o platform.o capabilities.o core.o -o runtime.o
