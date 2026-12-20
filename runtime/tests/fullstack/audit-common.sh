# shellcheck shell=bash
# Shared by the standalone CLI and fullstack audits.
audit_file() {
    local f=$1 kind=$2 log=$3 needed
    local bad='__rust_|rust_eh_personality|rust_begin_unwind|core::panicking|_RN[vCsNt]|_ZN[0-9]+(std|core|alloc)|_ZN.*17h[0-9a-f]{16}E|\.rlib\b|\.rcgu\.o|/rustc/|/\.cargo/|/buck-out/|libwasmtime|wasmtime_engine|cranelift_codegen|lib(curl|sqlite3?)\.(so|a|dylib)|(^|[[:space:]])_?(curl_|sqlite3?_)'
    if [[ $kind != oracle ]]; then
        bad+='|lib(ssl|crypto)\.(so|a|dylib)|(^|[[:space:]])_?(EVP_|SSL_|OPENSSL_|CRYPTO_|HMAC_|X509_|BIO_)'
    fi
    test -s "$f"
    sha256sum "$f" | tee -a "${log%/*}/sha256"
    readelf -hlWd "$f" >"$log.elf"
    nm -a "$f" >"$log.nm" 2>"$log.diagnostics"
    nm -u "$f" >"$log.undef" 2>>"$log.diagnostics"
    strings -a "$f" >"$log.strings"
    if grep -Ei 'wasmtime|cranelift|sqlite3_|curl_' "$log".{elf,nm}; then exit 1; fi
    if grep -E "$bad" "$log".{elf,nm,strings}; then exit 1; fi
    if [[ $kind != stripped && $kind != emulator ]]; then test -s "$log.nm"; fi
    if [[ $kind == archive ]]; then
        awk '$1 == "U" {print $2}' "$log.undef" >"$log.imports"
        if [[ ${f##*/} == libhirsel_core_rt.a ]]; then
            ar t "$f" | diff -u <(printf '%s\n' runtime.o slab.o pools.o hirsel_pack_open_pool.o entry.c.pic.o) -
            nm -gj --defined-only "$f" | sort >"$log.globals"
            comm -23 <(sort -u "$log.imports") "$log.globals" >"$log.external"
            grep '^_*hirsel_' "$log.external" | diff -u <(echo hirsel_data_decode_component) -
            if grep -Ev '^(__errno_location|bcmp|bzero|close|closedir|fdopendir|freeifaddrs|getenv|getifaddrs|getpagesize|getpid|hirsel_data_decode_component|memcmp|memcpy|memmove|memset|mprotect|open|personality|pthread_create|pthread_getspecific|pthread_join|pthread_key_create|pthread_setspecific|readdir_r|round|roundf|sched_yield|unsetenv|write)$' "$log.external"; then exit 1; fi
            return
        fi
        test "$(ar t "$f")" = runtime.o
        if grep -Ev '^(__errno_location|calloc|close|closedir|fdopendir|free|freeifaddrs|getenv|getifaddrs|getpid|lseek|open|pthread_create|pthread_getspecific|pthread_join|pthread_key_create|pthread_setspecific|readdir_r|unsetenv|write)$' "$log.imports"; then exit 1; fi
        return
    fi
    needed=$(sed -n 's/.*(NEEDED).*\[\(.*\)\].*/\1/p' "$log.elf" | sort | paste -sd,)
    case $kind in
        oracle) test "$needed" = libc.so.6,libcrypto.so.3,libssl.so.3 ;;
        dynamic) test "$needed" = libc.so.6 ;;
        emulator)
            if grep -E '^[[:space:]]+INTERP|\(NEEDED\)' "$log.elf"; then exit 1; fi
            test ! -s "$log.undef"
            return ;;
        static|stripped)
            if grep -E '^[[:space:]]+(INTERP|DYNAMIC)|\(NEEDED\)' "$log.elf"; then exit 1; fi
            test ! -s "$log.undef"
            return ;;
        *) exit 1 ;;
    esac
    ldd "$f" >"$log.ldd"
    if grep -E "$bad|not found" "$log.ldd"; then exit 1; fi
    echo "$kind NEEDED $needed"
}

audit_slots() {
    local image=$1 symbols=$2 base=$3 log=$4 address offset
    local slots=35
    sed -nE '/^    let specs:/,/^    \]$/s/^        \([012], "([a-z_]+)", (true|false)\),$/hirsel_core_\1/p' \
        "${here:?}/../../../tools/self-hosting/prepared_link.hirsel" >"$log.order"
    test "$(wc -l <"$log.order")" = "$slots"
    address=$(awk '$3=="hirsel_launcher_abi" {print $1}' "$symbols")
    [[ $address =~ ^[0-9a-f]{16}$ ]]
    offset=$((16#$address - base))
    test "$(dd if="$image" bs=1 skip="$offset" count=16 status=none)" = HIRSEL_LSH_ABI02
    test "$(od -An -v -tu8 -j $((offset + 16)) -N16 "$image" | xargs)" = "1 $slots"
    awk 'NR==FNR && $2=="T" {addr[$3]=$1}
        NR!=FNR {if (!addr[$1] || seen[addr[$1]]++) exit 1; print addr[$1]}' \
        "$symbols" "$log.order" >"$log.expected"
    od -An -v -tx8 -w8 -j $((offset + 56)) -N "$((slots * 8))" "$image" |
        awk '{print $1}' | diff -u "$log.expected" -
    echo "$image $slots/$slots launcher slots"
}
