#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$1/compiler/hirsel-code-admission"
{
    sed -n '1,5p; /^pub type DigestKey =/,/^pub fn digest_bytes/{ /^pub fn digest_bytes/!p; }' identity.hirsel
    head -1 prepared.hirsel
    sed -n '/^fn lane_name(/,/^}/p' contained.hirsel
    sed '/^fn number(/,$d' wire.hirsel
    sed -n '/^fn box_debit(/,/^}/p' tests/wasm_box.hirsel
    cat wasm{,_code,_exec,_values,_run}.hirsel "$here/guest.hirsel"
} > "$3/guest-unit.hirsel"
"$2/compiler/driver" runtime-object < "$3/guest-unit.hirsel" > "$3/guest.o"
gcc -static -no-pie -Wl,-z,noexecstack "$3/guest.o" "$2/lib/libhirsel_rt_linux_x86_64.a" -o "$3/guest"
cp -R "$2/toolchain/compiler" "$3/compiler"
cd "$3/compiler"
chmod u+w hirsel-compiler/{main,native_object}.hirsel
cp "$1/tools/hirsel-precompile/native/emit.hirsel" hirsel-compiler/main.hirsel
cat "$1/tools/self-hosting/prepared_link.hirsel" "$1/tools/hirsel-precompile/native/arm.hirsel" >>hirsel-compiler/native_object.hirsel
"$cli" build hirsel-compiler --frozen -o emit
./emit linux-arm64 <"$3/guest-unit.hirsel" >"$3/guest-arm.o"
aarch64-linux-gnu-objcopy --redefine-sym hirsel_core_validate_entry=main "$3/guest-arm.o"
aarch64-linux-gnu-gcc -static -no-pie -Wl,-Ttext-segment=0x800000,-z,noexecstack "$3/guest-arm.o" \
    "$libs/libhirsel_rt_linux_arm64.a" -o "$3/guest-arm"
