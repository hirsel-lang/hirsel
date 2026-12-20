#!/usr/bin/env bash
# Qualify the unmodified runtime and the portable packed kernel separately.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/../../.."
tool=$(realpath "${1:?rt-build}")
dest=$(realpath -m "${2:-tools/pack-host/.build/targets}")
for run in first second; do
    out=$dest/$run
    bash runtime/build.sh "$tool" "$out"
    for target in linux-x86_64 linux-arm64 darwin-arm64; do
        base=libhirsel_rt_${target//-/_}
        count=577
        if [[ $target == darwin-* ]]; then count=575; fi
        test "$(wc -l <"$out/$base.exports")" = "$count"
        cat tools/pack-host/native/kernel.{abi,hirsel} |
            "$tool" --runtime-build --target="$target" --emit=obj >"$out/$target.kernel.o"
        cat runtime/hirsel-rt-tls/pq/keccak{,_api}.hirsel tools/pack-host/native/mldsa.hirsel |
            "$tool" --runtime-build --target="$target" --emit=obj >"$out/$target.verify.o"
        llvm-nm -g --defined-only "$out/$target.kernel.o" |
            awk '$2=="T" {print $3}' | sed 's/^_//' | sort |
            diff -u <(printf 'hirsel_core_%s\n' give_back_unit_root pack_admit pack_close pack_open pack_stop widen_unit_root) -
        llvm-nm -u "$out/$target.verify.o" >"$dest/imports"
        test ! -s "$dest/imports"
    done
    llvm-objdump -h "$out"/darwin-arm64.*.o >"$out/darwin.txt"
    test "$(grep -c 'file format mach-o arm64' "$out/darwin.txt")" = 2
    llvm-nm "$out"/*.{a,o} >"$dest/symbols"
    if grep -Ei '([[:space:]]_?(EVP_|OPENSSL_|SSL_|CRYPTO_|PQCLEAN_|__rust_|_ZN[0-9]+(core|std|alloc|rustc|hirsel_)))' "$dest/symbols"; then
        exit 1
    fi
done
for path in "$dest"/first/*.{a,o,exports}; do
    cmp "$path" "$dest/second/${path##*/}"
done
echo 'Both builds match across all three targets'
