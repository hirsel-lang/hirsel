#!/bin/sh
# Rebuilds ../ffi_laws/contained/box.wasm from box.c and box_traps.s, without
# their imports, byte for byte (FFI-10) and repins it in that hirsel.hdata. Then
# does the same for box.wasm here, with the imports.
# CLANG, WASM_LD and LLVM_OBJCOPY name LLVM 21
# tools with the WebAssembly target.
set -eu
cd "$(dirname "$0")"
compiler=${HIRSEL:-hirsel}
clang=${CLANG:?set CLANG to an LLVM 21 clang with the wasm32 target}
wasm_ld=${WASM_LD:?set WASM_LD to LLVM 21 wasm-ld}
objcopy=${LLVM_OBJCOPY:?set LLVM_OBJCOPY to LLVM 21 llvm-objcopy}
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
build() {
    dir=$1 unit=$2 define=$3
    shift 3
    rm -f "$stage"/*
    "$compiler" inspect "$dir" --foreign-header "$unit" "$@" > "$stage/native.h"
    "$compiler" inspect "$dir" --foreign-abi "$unit" "$@" > "$stage/abi.txt"
    "$clang" --target=wasm32-unknown-unknown -nostdlib -O2 -fno-ident -fno-builtin $define \
        -ffile-prefix-map="$PWD"=. -I "$stage" -c box.c -o "$stage/box.o"
    "$clang" --target=wasm32-unknown-unknown -msimd128 -c box_traps.s -o "$stage/box_traps.o"
    exports=$(sed -n 's/^pub fn \([a-z_0-9]*\)(.*/--export=hwl_\1/p' "$dir/native.hirsel")
    # --table-base=3 makes the table 4 elements: slots 0 to 2 null, slot 3 slot_target.
    "$wasm_ld" --no-entry --strip-debug --stack-first -z stack-size=16384 \
        --initial-memory=131072 --table-base=3 $exports --export=hwl_loan_area \
        "$stage/box.o" "$stage/box_traps.o" -o "$stage/box.wasm"
    "$objcopy" --add-section=hirsel_abi="$stage/abi.txt" "$stage/box.wasm"
    pin=$(sha256sum "$stage/box.wasm" | cut -d' ' -f1)
    # Update only the guest built here. Other rows have independent pins.
    awk -v pin="$pin" '
        /^[[:space:]]*file:/ { box = ($2 == "\"box.wasm\",") }
        box && /^[[:space:]]*sha256: "[0-9a-f]+",$/ { sub(/"[0-9a-f]+"/, "\"" pin "\""); ++pins }
        { print }
        END { if (pins != 1) exit 1 }
    ' "$dir/hirsel.hdata" > "$stage/hirsel.hdata"
    cp "$stage/box.wasm" "$dir/box.wasm"
    cp "$stage/hirsel.hdata" "$dir/hirsel.hdata"
}
build ../ffi_laws/contained hirsel.ai/ffi_contained@1/native -DNO_IMPORTS "$@"
build . hirsel.ai/wasm_laws@1/native "" "$@"
