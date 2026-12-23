#!/usr/bin/env bash
# Inspect the actual archive index, unlinked relocation operands and linked PCs.
set -euo pipefail
export LC_ALL=C
tool=$(realpath "${1:?pass rt-build}")
mkdir -p "${2:?pass an output directory}"
out=$(realpath "$2")
runtime=$(realpath "${3:-$(dirname "$0")/../../..}")
cd "$(dirname "$0")/../../.."
host=runtime/hirsel-rt-host
fixture=compiler/hirsel-runtime-build/tests
lib=$out/libhirsel_rt_linux_arm64.a
arm=("$tool" --runtime-build --target=linux-arm64)
"${arm[@]}" --emit=obj "$fixture/package" > "$out/abi.o"
readelf -Wr "$out/abi.o" > "$out/abi.rel"
for kind in ADR_PREL_PG_HI21 ADD_ABS_LO12_NC TLSLE_ADD_TPREL_HI12 TLSLE_ADD_TPREL_LO12_NC; do
    grep -wq "R_AARCH64_$kind" "$out/abi.rel"
done

"${arm[@]}" --emit=obj "$fixture/package/native/matrix.hirsel" > "$out/matrix.o"
aarch64-linux-gnu-gcc -std=c11 -O2 -Wall -Wextra -Werror -DABI_MATRIX_ONLY \
    "$fixture/abi.c" "$out/matrix.o" -o "$out/matrix"
"${QEMU_AARCH64:-qemu-aarch64-static}" -L /usr/aarch64-linux-gnu "$out/matrix"
echo 'Linux arm64 C ABI matrix passed'

"${arm[@]}" --emit=archive "$fixture/unwind.hirsel" > "$out/unwind.a"
readelf -Wr "$out/unwind.a" > "$out/unwind.rel"
test "$(grep -cw R_AARCH64_PREL64 "$out/unwind.rel")" = 4
aarch64-linux-gnu-gcc -std=c11 -O2 -fomit-frame-pointer -Wall -Wextra -Werror \
    -fPIE -pie -Wl,-z,text "$fixture/unwind.c" "$out/unwind.a" -o "$out/unwind"
readelf -h "$out/unwind" > "$out/unwind.header"
grep -Eq 'Type: +DYN' "$out/unwind.header"
"${QEMU_AARCH64:-qemu-aarch64-static}" -L /usr/aarch64-linux-gnu "$out/unwind"

if [[ $# -lt 3 && ! -d $host ]]; then exit 0; fi
cd "$runtime"
"${arm[@]}" --emit=archive "$host" > "$lib"
"$tool" --runtime-build --emit=obj --target=linux-arm64 "$host" > "$out/host.o"
ar p "$lib" runtime.o | cmp "$out/host.o" -
readelf -W -h -r -s --debug-dump=frames "$lib" > "$out/host.txt"
grep -Eq 'Machine: +AArch64' "$out/host.txt"
grep -Eq 'Class: +ELF64' "$out/host.txt"
grep -q 'Return address column: 30' "$out/host.txt"
grep -q 'DW_CFA_offset: r30 (x30) at cfa-8' "$out/host.txt"
grep -q 'DW_CFA_def_cfa_register: r29' "$out/host.txt"
grep -q 'R_AARCH64_CALL26' "$out/host.txt"
grep -q 'R_AARCH64_PREL64' "$out/host.txt"
awk '$4=="FUNC" && $5=="GLOBAL" {print $8}' "$out/host.txt" | sort > "$out/exports"
sed -n 's/^pub fn \(hirsel_core_host_[a-z0-9_]*\)(.*/\1/p' "$host"/native/*.hirsel |
    sort | cmp "$out/exports" -
nm --print-armap "$lib" | awk '$2=="in" && $3=="runtime.o" {print $1}' | sort | cmp "$out/exports" -
aarch64-linux-gnu-objdump -dr "$lib" > "$out/host.dis"
grep -Eq '(ldu?r|mov)[[:space:]]+x8, ' "$out/host.dis"
grep -Eq 'svc[[:space:]]+#0x0$' "$out/host.dis"
if grep -Eq 'undefined|\.inst|svc[[:space:]]+#0x[1-9a-f]' "$out/host.dis"; then exit 1; fi
"${arm[@]}" --emit=archive runtime/hirsel-rt-contained > "$out/contained.a"
"${arm[@]}" --emit=obj --entry=hirsel_core_supervisor runtime/hirsel-rt-contained/tests/supervisor.hirsel > "$out/supervisor.o"
for mode in static pie; do
    exe=$out/supervisor.$mode
    link=(-static)
    if [[ $mode == pie ]]; then link=(-pie --no-dynamic-linker); fi
    aarch64-linux-gnu-ld -m aarch64linux "${link[@]}" -z text -e hirsel_core_supervisor \
        "$out/supervisor.o" "$out/contained.a" "$lib" -o "$exe"
    test -z "$(nm -u "$exe")"
    nm -n "$exe" | awk '$2 ~ /^[tT]$/ {print $1}' > "$exe.pcs"
    readelf --debug-dump=frames "$exe" | sed -n 's/^.* FDE .* pc=\([0-9a-f]*\)\.\..*/\1/p' | sort > "$exe.frames"
    test -s "$exe.pcs"
    cmp "$exe.pcs" "$exe.frames"
    echo "$mode: $(wc -l < "$out/exports") host exports, $(wc -l < "$exe.frames") linked supervisor and runtime FDEs"
done
