#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
exe=$(realpath "${1:?pass the staged CLI}")
dir=${2:?pass a fresh audit directory}
mkdir "$dir"
bad='__rust_|rust_eh_personality|rust_begin_unwind|core::panicking|^_RN[vCsNt]|^_ZN[0-9]+(std|core|alloc)[0-9]+|\.rlib$|\.rcgu\.o$|libsqlite3|sqlite3_(open|close|prepare)|libwasmtime|wasmtime_engine|cranelift_codegen|/\.cargo/|/buck-out/|lib(ssl|crypto|curl)\.(so|a)|(^|[[:space:]])(EVP_|SSL_|OPENSSL_|CRYPTO_)'
for file in "$exe" "$(dirname "$exe")"/toolchain/{launcher-shell,tasks-shell}; do
    name=${file##*/}
    sha256sum "$file" | tee -a "$dir/sha256"
    stat -c '%s bytes' "$file"
    readelf -hlWd "$file" > "$dir/$name.elf"
    nm -a "$file" > "$dir/$name.nm" 2> "$dir/$name.nm-diagnostics"
    nm -u "$file" > "$dir/$name.undefined" 2>> "$dir/$name.nm-diagnostics"
    strings -a "$file" > "$dir/$name.strings"
    if [[ $name == tasks-shell ]]; then
        test "$(sed -n 's/.*(NEEDED).*\[\(.*\)\].*/\1/p' "$dir/$name.elf")" = libc.so.6
        echo 'Tasks shell requires libc.so.6'
    else
        if grep -E '^[[:space:]]+(INTERP|DYNAMIC)|\(NEEDED\)' "$dir/$name.elf"; then exit 1; fi
        test ! -s "$dir/$name.undefined"
    fi
    if grep -Ei "$bad" "$dir/$name".{elf,nm,strings}; then exit 1; fi
    if [[ $name == launcher-shell ]]; then test -s "$dir/$name.nm"; fi
    if [[ ! -s "$dir/$name.nm" ]]; then echo "stripped, no symbol proof"; fi
done
