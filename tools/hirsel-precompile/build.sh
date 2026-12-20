#!/usr/bin/env bash
# Build the object emitter once from the prepared kit's pinned compiler sources.
set -euo pipefail
kit=$(realpath "${1:?pass the extracted Linux x86-64 native kit}")
builder=$(realpath "${2:?pass the matching Hirsel rt-build}")
lib=$(realpath "${3:?pass the three runtime archives directory}")
source "$(dirname "$0")/../../runtime/inputs.sh"
desktop_targets "$4"
out=$(realpath -m "${5:?pass the kit staging root}")
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp -R "$kit/toolchain/compiler" "$work/"
(
    cd "$work/compiler"
    chmod u+w hirsel-compiler/{main,native_object}.hirsel
)
cp native/emit.hirsel "$work/compiler/hirsel-compiler/main.hirsel"
cat native/arm.hirsel >> "$work/compiler/hirsel-compiler/native_object.hirsel"
(cd "$work/compiler" && "$kit/hirsel" build hirsel-compiler --frozen -o emit)
cat main.hirsel module.hirsel code.hirsel operators.hirsel > "$work/program"
for target in "${targets[@]}"; do
    "$work/compiler/emit" "$target" < "$work/program" > "$work/program.o"
    cat native/extern.inc native/{guard,${target%%-*}}.hirsel |
        "$builder" --runtime-build --target="$target" --emit=obj > "$work/guard.o"
    archive="$lib/libhirsel_rt_${target//-/_}.a"
    dest="$out/$target/libexec/hirsel"
    mkdir -p "$dest"
    image=$dest/hirsel-precompile
    if [[ $target == darwin-arm64 ]]; then
        ld64.lld-21 -arch arm64 -platform_version macos 26 26 -no_fixup_chains -e _hirsel_core_guard_entry \
            "$work/guard.o" "$work/program.o" "$archive" "$sdk" -o "$image"
    else
        "$(command -v llvm-objcopy-21 || command -v objcopy)" --redefine-sym hirsel_core_guard_entry=main "$work/guard.o"
        if [[ $target == linux-x86_64 ]]; then
            objcopy --redefine-sym main=hirsel_core_validate_entry "$work/program.o"
            cc=(gcc)
        else
            cc=(aarch64-linux-gnu-gcc "-Wl,-Ttext-segment=0x800000")
        fi
        "${cc[@]}" -static -no-pie -Wl,-z,noexecstack "$work/guard.o" "$work/program.o" "$archive" -o "$image"
    fi
    chmod 500 "$image"
done
