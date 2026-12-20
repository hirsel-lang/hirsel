#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
. "$here/launch.sh"
cd "$out"
printf '\0' >accept
printf '\1failed to parse WebAssembly module' >malformed
printf '0061736d01000000010401600000030201000a07010500fe03000b' | xxd -r -p >disabled.wasm
for arch in x86_64 arm64; do
    cd "$out/$arch"
    guest=(../guest)
    if [[ $arch == arm64 ]]; then guest=("$qemu" -cpu max ../guest-arm); fi
    for plan in 0 1 2; do
        byte "$plan" >header
        printf '\0\0\0\4\0\0\0\0' >>header
        for operand in 19 20; do
            printf '0061736d010000000105016000017f03020100070a0106616e7377657200000a09010700411741%02x6a0b' "$operand" |
                xxd -r -p >module
            cat header module >request
            launch 4 ./validate HIRSEL_MEMORY_LIMIT=64M <request >reply
            cmp ../accept reply
            tail -c+10 request | "${guest[@]}" >result
            test "$(cat result)" = "$((23 + operand))"
            echo "$arch plan $plan accepted and executed answer() = $(cat result)"
        done
        { cat header; printf bad; } | launch 4 ./validate HIRSEL_MEMORY_LIMIT=64M >reply
        cmp ../malformed reply
        cat header ../disabled.wasm | launch 4 ./validate HIRSEL_MEMORY_LIMIT=64M >reply
        test "$(od -An -tu1 -N1 reply | tr -d ' ')" = 1
        printf "\1unsupported operator" | cmp - reply
        echo "$arch plan $plan rejected malformed and disabled atomic instruction ($(tail -c+2 reply))"
    done
    printf '\0\377\377\377\3\0\0\0\0' | launch 7 ./validate HIRSEL_MEMORY_LIMIT=64M >reply
    test ! -s reply
    echo "$arch budget below 64 MiB refused with exit 71 and empty reply"
done
