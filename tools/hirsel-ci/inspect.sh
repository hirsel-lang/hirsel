#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/../.."
d=target/hirsel-ci/${1:?expected target}
image=$d/native-ci
case $1 in
    linux-x86_64) arch='Advanced Micro Devices X86-64';;
    linux-arm64) arch=AArch64;;
    darwin-arm64) arch=arm64;;
    *) exit 2;;
esac
if [[ $1 == darwin-* ]]; then
    file "$image" | grep -F 'Mach-O 64-bit arm64 executable'
    libs=$(llvm-objdump-21 --macho --dylibs-used "$image" | awk 'NR > 1 {print $1}')
    [[ $libs == /usr/lib/libSystem.B.dylib ]]
    echo "$libs"
else
    readelf -h "$image" | grep -F 'Machine:' | grep -F "$arch"
    readelf -l "$image" > "$d/headers"
    if grep -E 'INTERP|DYNAMIC' "$d/headers"; then exit 1; fi
    undefined=$(nm -u "$image")
    [[ -z $undefined ]]
fi
llvm-nm-21 "$image" > "$d/symbols"
for symbol in ci_spawn ci_wait exec_launch exec_release os_exec_ops; do
    grep -Eq "[[:space:]]_?hirsel_core_$symbol$" "$d/symbols"
done
test -s "$d/link.map"
if grep -Ei 'rust_eh_personality|__rust_|\.rcgu\.o|\.rlib\b|lib(crypto|ssl|curl|sqlite3?|rustc[^ /]*)\.(a|so|dylib)\b|[[:space:]]_?(OPENSSL_|EVP_|SSL_|sqlite3_|curl_)' "$d/link.map" "$d/symbols"; then
    exit 1
fi
echo "$1 native Exec linkage passed"
