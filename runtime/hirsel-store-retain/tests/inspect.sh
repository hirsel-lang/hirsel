#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
first=$1
second=$2
image=$first/hirsel-store-retain
target=$(cat "$first/target")
[[ $(cat "$second/target") == "$target" ]]
cmp "$image" "$second/hirsel-store-retain"
echo "$target byte-identical"
file "$image"
sha256sum "$image" "$second/hirsel-store-retain"
llvm-nm-21 -j "$image" >"$first/symbols"
llvm-nm-21 -uj "$image" >"$first/imports"
case "$target" in
    darwin-arm64)
        llvm-objdump-21 --macho --private-headers "$image" >"$first/headers"
        grep -E '^MH_MAGIC_64 +ARM64 .* EXECUTE ' "$first/headers"
        for cmd in LC_MAIN LC_SYMTAB LC_LOAD_DYLIB LC_CODE_SIGNATURE; do
            grep -w "cmd $cmd" "$first/headers"
        done
        grep -E 'entryoff | nsyms | name /' "$first/headers"
        [[ $(awk '$1=="cmd"{cmd=$2} $1=="name"{print cmd, $2}' "$first/headers") == \
            $'LC_LOAD_DYLINKER /usr/lib/dyld\nLC_LOAD_DYLIB /usr/lib/libSystem.B.dylib' ]]
        [[ $(awk '$1=="entryoff"{print $2}' "$first/headers") -gt 0 ]]
        grep -Fx _main "$first/symbols"
        for sym in _flock _renameatx_np _fdopendir _fcntl _pread; do
            grep -Fx "$sym" "$first/imports"
        done
        ;;
    linux-x86_64|linux-arm64)
        machine=X86-64
        if [[ $target == linux-arm64 ]]; then machine=AArch64; fi
        readelf -Whl "$image" >"$first/headers"
        awk -v cpu="$machine" '/Machine:/ {arch=$0 ~ cpu}
            /Type:/ {exe=$2=="EXEC"} /INTERP|DYNAMIC/ {dyn=1} END {exit !arch || !exe || dyn}' "$first/headers"
        [[ ! -s $first/imports ]]
        grep -E '^(LOAD|START GROUP)' "$first/link.map" | head -40
        ;;
    *) exit 64 ;;
esac
grep -Ex '_?hirsel_core_retain_run' "$first/symbols"
awk '/^_?hirsel_/{print; bad=1} END {exit bad}' "$first/imports"
awk '/(__rust_|rust_eh_personality|^_+R[NCMX]|_ZN.*17h[0-9a-f]{16}E|\.rlib|\/rustc\/|^_?(OPENSSL_|EVP_|SSL_|CRYPTO_|HMAC_|sqlite3_)|lib(crypto|ssl|sqlite3)\.(a|so|dylib))/ {print; bad=1} END {exit bad}' "$first/symbols" "$first/link.map"
echo "$(wc -l <"$first/symbols") symbols, $(wc -l <"$first/imports") imports, no Rust, OpenSSL, SQLite or unresolved Hirsel symbols"
