#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
dir=${1:?pass the build directory}
image=$dir/hirsel-store-retain
target=$(cat "$dir/target")
file "$image"
llvm-nm-21 -j "$image" >"$dir/symbols"
llvm-nm-21 -uj "$image" >"$dir/imports"
case "$target" in
    darwin-arm64)
        llvm-objdump-21 --macho --private-headers "$image" >"$dir/headers"
        grep -E '^MH_MAGIC_64 +ARM64 .* EXECUTE ' "$dir/headers"
        for cmd in LC_MAIN LC_SYMTAB LC_LOAD_DYLIB LC_CODE_SIGNATURE; do
            grep -w "cmd $cmd" "$dir/headers"
        done
        grep -E 'entryoff | nsyms | name /' "$dir/headers"
        [[ $(awk '$1=="cmd"{cmd=$2} $1=="name"{print cmd, $2}' "$dir/headers") == \
            $'LC_LOAD_DYLINKER /usr/lib/dyld\nLC_LOAD_DYLIB /usr/lib/libSystem.B.dylib' ]]
        [[ $(awk '$1=="entryoff"{print $2}' "$dir/headers") -gt 0 ]]
        grep -Fx _main "$dir/symbols"
        grep -Fx _slot_hirsel_core_os_run "$dir/symbols"
        ;;
    linux-x86_64|linux-arm64)
        machine=X86-64
        if [[ $target == linux-arm64 ]]; then machine=AArch64; fi
        readelf -Whld "$image" >"$dir/headers"
        awk -v cpu="$machine" '/Machine:/ {arch=$0 ~ cpu}
            /Type:/ {pie=$2=="DYN"} /INTERP/ {interp=1} /TEXTREL/ {bad=1}
            /GNU_STACK/ {stack=$7=="RW"} /GNU_RELRO/ {relro=1}
            END {exit !arch || !pie || !interp || bad || !stack || !relro}' "$dir/headers"
        [[ $(awk '/NEEDED/ {print $NF}' "$dir/headers") == '[libc.so.6]' ]]
        readelf -p .hirsel_task_abi "$image" | grep -E 'hirsel-direct-.* linux-lp64 live'
        grep -Fx hirsel_core_os_run "$dir/symbols"
        ;;
    *) exit 64 ;;
esac
awk '/^_?hirsel_/{print; bad=1} END {exit bad}' "$dir/imports"
strings -a "$image" | awk '/(__rust_|rust_eh_personality|^_+R[NCMX]|_ZN.*17h[0-9a-f]{16}E|\.rlib|\/rustc\/|^_?(OPENSSL_|EVP_|SSL_|CRYPTO_|HMAC_|curl_|sqlite3_)|lib(crypto|ssl|curl|sqlite3)\.(a|so|dylib))/ {print; bad=1} END {exit bad}'
echo "$(wc -l <"$dir/symbols") symbols, $(wc -l <"$dir/imports") imports, no Rust, OpenSSL, libcurl, SQLite or unresolved Hirsel symbols"
