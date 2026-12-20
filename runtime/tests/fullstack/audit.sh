#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(dirname "$(realpath "$0")")
cd "$out"
mkdir audit
rust='rust_eh_personality|__rust_|rust_begin_unwind|core::panicking|_RN[vCsNt]|_ZN[0-9]+(std|core|alloc)|\.rlib|\.rcgu\.o|wasmtime|cranelift'
ssl='lib(crypto|ssl)\.|EVP_|OPENSSL_|CRYPTO_|SSL_'
check() {
    local f=$1 kind=$2 log="audit/$3" needed
    test -s "$f"
    sha256sum "$f" | tee -a audit/sha256
    readelf -hlWd "$f" >"$log.elf"
    nm -a "$f" >"$log.nm"
    nm -u "$f" >"$log.undef"
    if grep -Ei "$rust|sqlite3_" "$log.nm" "$log.elf"; then exit 1; fi
    if [[ $kind != oracle ]] && grep -E "$ssl" "$log.nm" "$log.elf"; then exit 1; fi
    if [[ $kind == archive ]]; then
        test -s "$log.nm"
        test "$(ar t "$f")" = runtime.o
        if awk '$1 == "U" {print $2}' "$log.undef" |
            grep -Ev '^(__errno_location|calloc|close|free|freeifaddrs|getenv|getifaddrs|getpid|lseek|open|pthread_create|pthread_getspecific|pthread_join|pthread_key_create|pthread_setspecific|unsetenv|write)$'; then exit 1; fi
        echo 'archive imports restricted to libc'
        return
    fi
    ldd "$f" >"$log.ldd" 2>&1 || grep -Eq 'not a dynamic executable|statically linked' "$log.ldd"
    needed=$(sed -n 's/.*(NEEDED).*\[\(.*\)\].*/\1/p' "$log.elf" | sort | paste -sd,)
    if [[ $kind == oracle ]]; then
        test "$needed" = libc.so.6,libcrypto.so.3,libssl.so.3
        echo "external OpenSSL oracle $needed"
        return
    fi
    if [[ $kind == tool ]]; then
        strings -a "$f" >"$log.strings"
        if grep -E 'rust_eh_personality|__rust_alloc|OPENSSL_init|EVP_Encrypt|libssl\.so|libcrypto\.so|wasmtime_engine' "$log.strings"; then exit 1; fi
        echo 'stripped host tool, static and string checks only'
    else
        test -s "$log.nm"
    fi
    if [[ -z $needed ]]; then
        if grep -w INTERP "$log.elf"; then exit 1; fi
        test ! -s "$log.undef"
        echo 'static, zero undefined'
    else
        test "$needed" = libc.so.6
        if grep -E "$ssl|not found" "$log.ldd"; then exit 1; fi
        echo "NEEDED $needed"
    fi
}
sed -nE '/^    let specs:/,/^    \]$/s/^        \([012], "([a-z_]+)", (true|false)\),$/hirsel_core_\1/p' \
    "$src/tools/self-hosting/prepared_link.hirsel" >audit/order
test "$(wc -l <audit/order)" = 31
for arch in x86_64 arm64; do
    lib=$libs/libhirsel_rt_linux_$arch.a
    cmp "$lib" "$base/master-577/unpacked/linux-$arch/lib/libhirsel_rt_linux_$arch.a"
    check "$lib" archive "$arch-rt"
    nm -g --defined-only "$lib" | awk 'NF==3 {print $3}' | sort -u >"audit/$arch-rt.exports"
    test "$(wc -l <"audit/$arch-rt.exports")" = 577
    check "$libs/libhirsel_pq_linux_$arch.a" archive "$arch-pq"
    shell=$base/master-577/unpacked/linux-$arch/toolchain/launcher-shell
    check "$shell" image "$arch-launcher"
    offset=$(grep -aob HIRSEL_LSH_ABI01 "$shell" | cut -d: -f1)
    test "$(od -An -tu8 -j $((offset + 24)) -N8 "$shell" | tr -d ' ')" = 31
    od -An -v -tx8 -w8 -j $((offset + 56)) -N248 "$shell" | awk '{print $1}' >"audit/$arch-slots"
    awk 'NR==FNR && $2=="T" {addr[$3]=$1} NR!=FNR {print addr[$1]}' "audit/$arch-launcher.nm" audit/order |
        cmp - "audit/$arch-slots"
    echo "$arch 577 runtime exports and 31/31 launcher slots"
    helper=helper
    if [[ $arch == arm64 ]]; then helper=subject; fi
    cmp "$helpers/linux-$arch/hirsel-exec-helper" "$arch/$helper"
    for image in "$helper" child/worker child/validate recover cross; do
        check "$arch/$image" image "$arch-${image##*/}"
    done
done
check host.a archive host
check "$direct/current/libhirsel_direct_network_v1.a" archive direct
for f in client guest guest-arm network "$direct/tls" "$direct/core-builder" "$builder" "$kit/compiler/driver" compiler/emit; do
    check "$f" image "${f##*/}"
done
cmp arm64/child/emulator "$qemu"
check arm64/child/emulator tool qemu
check "$kit/hirsel" tool compiler
check "$direct/peer" oracle oracle
bash "$here/audit-cli.sh" "$cli" "$out/audit/native-cli"
echo "audited $(wc -l <audit/sha256) distinct images and archives"
