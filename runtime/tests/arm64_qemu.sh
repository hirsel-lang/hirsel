#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?pass rt-build}")
out=$(realpath "${2:?pass archive directory}")
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"$tool" --runtime-build --emit=obj --target=linux-arm64 tests/arm64_probe.hirsel >"$work/probe.o"
aarch64-linux-gnu-objdump -d "$work/probe.o" >"$work/dis"
for op in svc ldar stlr casal ldaddal; do grep -wq "$op" "$work/dis"; done
aarch64-linux-gnu-gcc -static -pthread -std=c11 -O2 -Wall -Wextra -Werror -Iinclude \
    tests/arm64_qemu.c "$work/probe.o" "$out/libhirsel_rt_linux_arm64.a" "$out/libhirsel_pq_linux_arm64.a" -o "$out/arm64_qemu"
readelf -hlW "$out/arm64_qemu" >"$work/elf"
grep -q AArch64 "$work/elf"
if grep -w INTERP "$work/elf"; then exit 1; fi
test -z "$(aarch64-linux-gnu-nm -u "$out/arm64_qemu")"
cp ../core/core/tests/vectors/mlkem/{keygen,encapsulation,decapsulation}.bin "$work"
(cd "$work" && qemu-aarch64-static -cpu max "$out/arm64_qemu")
