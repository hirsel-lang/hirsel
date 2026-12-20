#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
lib=$(realpath "${1:?pass runtime/build.sh output directory}")
system=$(realpath "${2:?pass Darwin libSystem.tbd}")
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
bash frames.sh >"$work/frames"
for arch in x86_64 arm64; do
    cc=gcc
    runner=()
    if [[ $arch == arm64 ]]; then
        cc=aarch64-linux-gnu-gcc
        runner=(qemu-aarch64-static -cpu max)
    fi
    archive=$lib/libhirsel_rt_linux_$arch.a
    readelf -Ws "$archive" >"$work/symbols"
    for symbol in __hirsel_pool_address __hirsel_open_bound; do
        grep -Eq "GLOBAL +HIDDEN +[0-9]+ +$symbol$" "$work/symbols"
    done
    for name in slab pools; do
        "$cc" -std=c11 -O2 -Wall -Wextra -Werror -I../../include -static -pthread -Wl,-z,noexecstack \
            "$name.c" "$archive" -lm -o "$work/$name"
        test -z "$(nm -u "$work/$name")"
        nm "$work/$name" >"$work/linked"
        if [[ $name == slab ]]; then
            if grep -E ' (hirsel_pack_open_pool|__hirsel_open_bound|hirsel_core_data_decode)$' "$work/linked"; then exit 1; fi
        else
            grep -qw hirsel_pack_open_pool "$work/linked"
        fi
        (cd "$work" && "${runner[@]}" "./$name" <frames)
    done
    echo "Linux $arch with and without Loader passed"
done
ld=${LD64_LLD:-ld64.lld}
if ! command -v "$ld" >/dev/null && [[ -z ${LD64_LLD:-} ]]; then ld=ld64.lld-21; fi
archive=$lib/libhirsel_rt_darwin_arm64.a
llvm-nm -m "$archive" >"$work/symbols"
for symbol in ___hirsel_pool_address ___hirsel_open_bound; do
    grep -q "private external $symbol$" "$work/symbols"
done
grep -q 'external _hirsel_pack_open_pool$' "$work/symbols"
printf '.globl _hirsel_data_decode_component\n_hirsel_data_decode_component: ret\n' |
    llvm-mc -triple=arm64-apple-macos26 -filetype=obj -o "$work/component.o"
link=("$ld" -dylib -arch arm64 -platform_version macos 26.0 26.0 -fatal_warnings -fixup_chains)
"${link[@]}" -u _hirsel_core_slab_main "$archive" "$system" -o "$work/slab.dylib"
llvm-nm "$work/slab.dylib" >"$work/linked"
grep -qw _hirsel_core_slab_main "$work/linked"
if grep -q _hirsel_pack_open_pool "$work/linked"; then exit 1; fi
"${link[@]}" -u _hirsel_pack_open_pool "$work/component.o" "$archive" "$system" -o "$work/pools.dylib"
llvm-nm -gj --defined-only "$work/pools.dylib" >"$work/linked"
grep -xq _hirsel_pack_open_pool "$work/linked"
if grep -E '^___hirsel_(pool_address|open_bound)$' "$work/linked"; then exit 1; fi
echo 'Darwin arm64 archive extraction, private externs and cross-link passed'
