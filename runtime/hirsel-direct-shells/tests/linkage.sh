#!/usr/bin/env bash
# Audit the final products and the inputs used to link the Direct consumers.
set -euo pipefail
export LC_ALL=C
cd "${1:?build directory}"
reject='hirsel_(fault_law_|test_platform|core_(fault_|store_crash_|test_hold))|lib(crypto|ssl)[.a-z0-9_]*\b|EVP_|(OPEN|LIBRE)?SSL_|CRYPTO_|SHA[0-9_]|HMAC|AES_|EC_|__rust_|rust_eh_personality|\.rlib\b|\.rcgu\.o|lib(std|rustc|hirsel_core_rt).*\.a\b|\b_R[NICM]|_ZN.*17h[0-9a-f]{16}E'
mode=${2:-native}
inspect() {
    local file=$1
    nm -u "$file" > "$file.undefined"
    nm -g --defined-only "$file" | awk 'NF==3 {print $3}' | sort > "$file.exports"
    sort -cu "$file.exports"
    if grep -E "$reject" "$file.undefined" "$file.exports"; then exit 1; fi
    if [[ $file == *.o && $file != runtime.o ]]; then return; fi
    if grep -i 'hirsel' "$file.undefined"; then exit 1; fi
    if [[ $file == *.a || $file == *.o ]]; then return; fi
    readelf -Wd "$file" > "$file.dynamic"
    if [[ $mode == aarch64 ]]; then
        readelf -h "$file" | grep -q AArch64
        qemu-aarch64-static -L /usr/aarch64-linux-gnu /usr/aarch64-linux-gnu/lib/ld-linux-aarch64.so.1 --list "./$file" > "$file.ldd"
    else
        ldd "$file" > "$file.ldd"
    fi
    local needed
    needed=$(awk '/NEEDED/ {print $NF}' "$file.dynamic")
    if [[ $mode == aarch64 && ($file == tls_live || $file == tls_connect) ]] &&
        grep -q ' U __stack_chk_guard@' "$file.undefined"; then
        # The AArch64 C probes import their stack canary from the loader.
        test "$needed" = $'[libc.so.6]\n[ld-linux-aarch64.so.1]'
    else
        test "$needed" = '[libc.so.6]'
    fi
    if grep -E 'lib(crypto|ssl)\.|not found' "$file.ldd"; then exit 1; fi
    echo "$file ${needed//$'\n'/ }"
}
for file in runtime.o runtime.a dispatch.o tls.o network.shell sim.shell dispatch tls tls_live tls_connect; do
    inspect "$file"
done
if [[ $mode == native ]]; then inspect pair; fi
if grep -E "$reject" network.map sim.map dispatch.map tls.map; then exit 1; fi
echo 'external TLS, Rust, duplicate exports and unresolved runtime symbols in linked products: 0'
