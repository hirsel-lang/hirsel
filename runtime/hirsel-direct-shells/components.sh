#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(dirname "$(realpath "$0")")
out=$(realpath "$1")
if [[ $2 == --assemble ]]; then
    target=$3
else
    builder=$(realpath "$2")
    lld=$(realpath -s "$3")
    target=linux-$4
fi
tls=$(realpath "${5:-$here/../hirsel-rt-tls}")
cd "$here"
if [[ $target == darwin-arm64 ]]; then
    cat darwin/host/*.hirsel platform/reactor/{shared,socket}.hirsel darwin/reactor/*.hirsel platform/tls/*.hirsel "$tls"/pq/keccak*.hirsel "$tls"/mldsa/*.hirsel > "$out/platform.hirsel"
    cat darwin/kernel.hirsel kernel/base/*.hirsel kernel/imports.inc kernel/*.hirsel arch/aarch64/isa.hirsel kernel/scheduled/*.hirsel > "$out/kernel.hirsel"
    cat darwin/process.hirsel core/imports.inc core/services/*.hirsel core/*.hirsel > "$out/core.hirsel"
    cat darwin/adapters.hirsel adapters/*.hirsel bare/imports.inc bare/*.hirsel > "$out/capabilities.hirsel"
else
    arch=${target#linux-}
    if [[ $arch == arm64 ]]; then arch=aarch64; fi
    cat platform/core-process.hirsel core/imports.inc core/services/*.hirsel core/*.hirsel > "$out/core.hirsel"
    cat platform/base.hirsel kernel/base/*.hirsel kernel/imports.inc kernel/*.hirsel "arch/$arch/isa.hirsel" kernel/scheduled/*.hirsel > "$out/kernel.hirsel"
    cat platform/host/*.hirsel platform/reactor/*.hirsel platform/tls/*.hirsel "$tls"/pq/keccak*.hirsel "$tls"/mldsa/*.hirsel > "$out/platform.hirsel"
    cat platform/adapters.hirsel platform/volume.hirsel "arch/$arch/files.hirsel" adapters/*.hirsel bare/imports.inc bare/*.hirsel > "$out/capabilities.hirsel"
fi
if [[ $2 == --assemble ]]; then exit 0; fi
cd "$out"
for unit in core kernel platform capabilities; do
    "$builder" --runtime-build --emit=obj --target="linux-${arch/aarch64/arm64}" < "$unit.hirsel" > "$unit.o"
done
"$lld" -r kernel.o platform.o capabilities.o core.o -o runtime.o
