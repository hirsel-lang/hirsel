#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
lib=$(realpath "${1:?pass the runtime/build.sh output directory}")
out=${2:?pass an output directory}
sdk=$(realpath "${3:?pass the macOS ARM64 libSystem SDK stub}")
for target in linux-x86_64 linux-arm64 darwin-arm64; do
    archive=$lib/libhirsel_rt_${target//-/_}.a
    mkdir -p "$out/$target"
    image=$out/$target/hirsel-exec-helper
    if [[ $target == darwin-* ]]; then
        ld64.lld-21 -arch arm64 -platform_version macos 26 26 -no_fixup_chains \
            -e _hirsel_core_exec_main -o "$image" "$archive" "$sdk"
    else
        cc=gcc
        if [[ $target == linux-arm64 ]]; then cc=aarch64-linux-gnu-gcc; fi
        "$cc" -static -no-pie -Wl,-z,noexecstack,-u,hirsel_core_exec_main,--defsym,main=hirsel_core_exec_main \
            -o "$image" "$archive"
    fi
    chmod 555 "$image"
    bash "$(dirname "$0")/tests/inspect.sh" "$target" "$image"
done
