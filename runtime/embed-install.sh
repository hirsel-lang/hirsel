#!/usr/bin/env bash
# embed-install.sh RT OUT embed|embed-gate COMPONENTS [LLVM]
# Builds the Apple embed slices and makes each installable: the slice gains the
# data-decode entry as entry.c.pic.o, sealed to the decode table and to
# COMPONENTS/<triple>/libhirsel_data_decode_component.a, which is placed beside it.
set -euo pipefail
export PATH=${PATH:-/usr/bin:/bin}
tool=$(realpath "${1:?pass rt-build}")
mkdir -p "${2:?pass an output directory}"
out=$(realpath "$2")
mode=${3:?pass embed or embed-gate}
components=$(realpath "${4:?pass the component directory}")
if [[ -n ${5:-} ]]; then
    llvm=$(realpath "$5")
    export PATH="$llvm/bin:$PATH" LD_LIBRARY_PATH="$llvm/lib"
fi
cc=$(command -v clang || command -v clang-21)
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
bash ./build.sh "$tool" "$work/bare" "$mode"
table=e2243e4dbf0ff56ccf1bd2ea57aaea61be35e6bb51e43944aa4095fea36b2b81
component=libhirsel_data_decode_component.a
for triple in aarch64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim; do
    case "$triple" in
        aarch64-apple-darwin) target=arm64-apple-macos26.0 ;;
        aarch64-apple-ios) target=arm64-apple-ios26.0 ;;
        aarch64-apple-ios-sim) target=arm64-apple-ios26.0-simulator ;;
    esac
    lib=$components/$triple/$component
    scratch=$work/$triple
    mkdir "$scratch"
    if [[ $(llvm-ar t "$lib") != hirsel_data_decode_component.o ]]; then
        echo "$lib: expected only hirsel_data_decode_component.o" >&2
        exit 1
    fi
    llvm-ar p "$lib" hirsel_data_decode_component.o >"$scratch/component.o"
    hex=$table$(sha256sum "$scratch/component.o" "$lib" | cut -d' ' -f1 | tr -d '\n')
    bytes=72,68,87,115,101,97,108,49$(sed -E 's/(..)/,0x\1/g' <<<"$hex")
    sed "s/\"HDWseal1\"/{$bytes}/" hirsel-core-rt/decode_entry.c >"$scratch/entry.c"
    "$cc" --target="$target" -fno-autolink -Wall -Wextra -Werror -O2 -c "$scratch/entry.c" \
        -o "$scratch/entry.c.pic.o"
    mkdir -p "$out/$triple"
    cp "$work/bare/$triple/libhirsel_core_rt.a" "$out/$triple/"
    (cd "$scratch" && llvm-ar --format=darwin rsD "$out/$triple/libhirsel_core_rt.a" entry.c.pic.o)
    if [[ $(llvm-ar t "$out/$triple/libhirsel_core_rt.a" | tr '\n' ' ') != "runtime.o entry.c.pic.o " ||
          $(grep -ao HDWseal1 "$out/$triple/libhirsel_core_rt.a" | wc -l) != 1 ]]; then
        echo "$triple: expected runtime.o and one sealed entry" >&2
        exit 1
    fi
    cp "$lib" "$out/$triple/"
    echo "$triple $mode: sealed the data-decode entry for $target"
done
