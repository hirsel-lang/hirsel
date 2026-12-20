#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$src/compiler/hirsel-code-admission"
{
    sed -n '1,5p; /^pub type DigestKey =/,/^pub fn digest_bytes/{ /^pub fn digest_bytes/!p; }' identity.hirsel
    head -1 prepared.hirsel
    sed -n '/^fn lane_name(/,/^}/p' contained.hirsel
    sed '/^fn number(/,$d' wire.hirsel
    sed -n '/^fn box_debit(/,/^}/p' tests/wasm_box.hirsel
    cat wasm{,_code,_exec,_values,_run}.hirsel "$here/guest.hirsel"
} > "$out/guest-unit.hirsel"
cp -R "$kit/toolchain/compiler" "$out/compiler"
cd "$out/compiler"
chmod u+w hirsel-compiler/{main,native_object}.hirsel
cp "$src/tools/hirsel-precompile/native/emit.hirsel" hirsel-compiler/main.hirsel
cat "$src/tools/hirsel-precompile/native/arm.hirsel" >>hirsel-compiler/native_object.hirsel
"$cli" build hirsel-compiler --frozen -o emit
./emit linux-x86_64 <"$out/guest-unit.hirsel" >"$out/guest.o"
gcc -static -no-pie -Wl,-z,noexecstack "$out/guest.o" "$kit/lib/libhirsel_core_rt.a" -o "$out/guest"
./emit linux-arm64 <"$out/guest-unit.hirsel" >"$out/guest-arm.o"
aarch64-linux-gnu-objcopy --redefine-sym hirsel_core_validate_entry=main "$out/guest-arm.o"
aarch64-linux-gnu-gcc -static -no-pie -Wl,-Ttext-segment=0x800000,-z,noexecstack "$out/guest-arm.o" \
    "$kits/linux-arm64/lib/libhirsel_core_rt.a" -o "$out/guest-arm"
