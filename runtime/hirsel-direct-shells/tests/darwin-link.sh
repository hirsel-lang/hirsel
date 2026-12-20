#!/usr/bin/env bash
# Resolve the complete slot table even for programs using only a few slots.
set -euo pipefail
export LC_ALL=C
sdk=$(realpath "${1:?arm64 macOS libSystem.tbd}")
cd "${2:?Darwin output directory}"
for kind in network sim; do
    lib=libhirsel_direct_${kind}_v1.a
    llvm-nm -g "$lib" > "$lib.symbols"
    grep -Eq " T _hirsel_core_scram_io$" "$lib.symbols"
    grep -Eq " T _hirsel_core_telemetry_io$" "$lib.symbols"
    if grep -E 'hirsel_(fault_law_|test_platform|core_(fault_|store_crash_|test_hold))' "$lib.symbols"; then exit 1; fi
    dylib=libhirsel_direct_${kind}_v1.dylib
    ld64.lld-21 -arch arm64 -platform_version macos 26 26 -no_fixup_chains -no_uuid \
        -dylib -install_name "@rpath/$dylib" -exported_symbols_list "$kind.exports" \
        "$kind.shell" "$lib" "$sdk" -o "$dylib"
    for image in "$dylib" "$kind.hkdf"; do
        llvm-objdump --macho --dylibs-used "$image" > "$image.dylibs"
        awk -v self="@rpath/$image" '/compatibility version/ && $1 != self {print $1}' "$image.dylibs" | diff -u <(echo /usr/lib/libSystem.B.dylib) -
        llvm-nm -ug "$image" > "$image.undefined"
        llvm-nm -g --defined-only "$image" | awk '{print $3}' | sort | cmp "$kind.exports" -
        if grep -Ei 'hirsel|rust|openssl|evp_|libcrypto|libssl' "$image.undefined"; then exit 1; fi
        echo "$image $(wc -l < "$kind.exports") exports, libSystem only"
    done
done
