#!/usr/bin/env bash
# Cross-check the reader and writer against LLVM on a Linux build host.
set -euo pipefail
export LC_ALL=C
tool=$(realpath "$1")
checker=$(realpath "$2")
mkdir -p "$3"
out=$(realpath "$3")
runtime=$(realpath "${4:-$(dirname "$0")/../../..}")
cd "$(dirname "$0")/../../.."
fixture=compiler/hirsel-runtime-build/tests
host=runtime/hirsel-rt-host-darwin
suffix=${LLVM_SUFFIX--21}

inspect() {
    local src=$1 name=$2 root=$3
    local obj="$out/$name.o" lib="$out/$name.a" linked="$out/$name.dylib"
    "$tool" --runtime-build --target=darwin-arm64 --emit=obj "$src" >"$obj"
    "$tool" --runtime-build --emit=archive --target=darwin-arm64 "$src" >"$lib"
    "llvm-ar$suffix" p "$lib" runtime.o | cmp "$obj" -
    for input in "$obj" "$lib"; do
        "llvm-objdump$suffix" --mattr=+lse -drh "$input" >"$input.dis"
        "llvm-objdump$suffix" -r "$input" >>"$input.dis"
        grep -Fq 'file format mach-o arm64' "$input.dis"
        for section in __text __data __bss __eh_frame; do grep -wq "$section" "$input.dis"; done
        if grep -Eq '<unknown>|[[:space:]]\.long[[:space:]]' "$input.dis"; then exit 1; fi
        "llvm-nm$suffix" -g --defined-only "$input" | awk '$2=="T" {print $3}' | sort >"$input.names"
    done
    cmp "$obj.names" "$lib.names"
    "llvm-nm$suffix" --print-armap "$lib" | awk '$2=="in" && $3=="runtime.o" {print $1}' | cmp "$obj.names" -
    "ld64.lld$suffix" -arch arm64 -platform_version macos 26 26 -dylib -undefined dynamic_lookup \
        -u "$root" -o "$linked" "$lib"
    "llvm-nm$suffix" -n "$linked" | awk '$2 ~ /^[tT]$/ {print $1}' >"$obj.pcs"
    "llvm-dwarfdump$suffix" --eh-frame "$linked" | sed -n 's/^.* FDE .* pc=\([0-9a-f]*\)\.\.\..*$/\1/p' | awk '{print substr("0000000000000000",1,16-length($1)) $1}' | sort >"$obj.frames"
    test -s "$obj.pcs"
    cmp "$obj.pcs" "$obj.frames"
    echo "$name arm64: $(wc -l <"$obj.names") exports, $(wc -l <"$obj.frames") linked FDEs"
}
inspect "$fixture/package" abi _hirsel_core_cross
"$tool" --runtime-build --target=darwin-arm64 --emit=obj "$fixture/package/native/matrix.hirsel" >"$out/matrix.o"
"clang$suffix" -target arm64-apple-macos26 -ffreestanding -fno-stack-protector \
    -std=c11 -O2 -Wall -Wextra -Werror -DABI_MATRIX_ONLY -c "$fixture/abi.c" -o "$out/matrix-c.o"
"ld64.lld$suffix" -arch arm64 -platform_version macos 26 26 -dylib \
    -o "$out/matrix.dylib" "$out/matrix-c.o" "$out/matrix.o"
test -z "$("llvm-nm$suffix" -u "$out/matrix.dylib")"
echo 'Darwin arm64 C ABI matrix cross-linked'
inspect "$fixture/darwin.hirsel" ordered _hirsel_core_ordered
(cd "$runtime" && inspect "$host" libhirsel_rt_darwin_arm64 _hirsel_core_host_spawn)
sed -n 's/^pub fn \(hirsel_core_host_[a-z0-9_]*\)(.*/_\1/p' "$runtime/$host"/native/*.hirsel |
    sort | cmp "$out/libhirsel_rt_darwin_arm64.a.names" -
for relocation in BRANCH26 PAGE21 PAGEOFF12 SUBTRACTOR UNSIGNED TLVP_LOAD_PAGE21 TLVP_LOAD_PAGEOFF12; do
    grep -wq "ARM64_RELOC_$relocation" "$out/abi.o.dis"
done
for op in fmul fadd fcmp blr; do grep -wq "$op" "$out/abi.o.dis"; done
for op in ldar stlr casal ldaddal dmb svc blr; do grep -wm1 "$op" "$out/ordered.o.dis"; done
for relocation in GOT_LOAD_PAGE21 GOT_LOAD_PAGEOFF12; do
    grep -wq "ARM64_RELOC_$relocation" "$out/ordered.o.dis"
done
printf '.text\n.globl _entry\n_entry:\n  b _external\n' |
    "llvm-mc$suffix" -triple=arm64-apple-macos11 -filetype=obj -o "$out/reference.o"
"llvm-objdump$suffix" -dr "$out/reference.o" | grep -w ARM64_RELOC_BRANCH26
cd compiler
"$checker" test hirsel-macho-input --all --filter /input/ --fixture "host=$out" --rerun -j 2 --test-timeout 300
