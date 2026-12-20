#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
# GNU nm accepts the same flags; Linux runners carry binutils, not LLVM.
nm_bin=$(command -v llvm-nm || command -v nm)
target=$1
image=$2
case $target in
    darwin-arm64)
        headers=$(llvm-objdump --macho --private-headers "$image")
        grep -E '^MH_MAGIC_64 +ARM64 .* EXECUTE ' <<<"$headers"
        for cmd in LC_MAIN LC_SYMTAB LC_LOAD_DYLIB LC_CODE_SIGNATURE; do
            grep -w "cmd $cmd" <<<"$headers"
        done
        grep -E 'entryoff | nsyms | name /' <<<"$headers"
        test "$(awk '$1=="cmd" {cmd=$2} $1=="name" {print cmd, $2}' <<<"$headers")" = \
            $'LC_LOAD_DYLINKER /usr/lib/dyld\nLC_LOAD_DYLIB /usr/lib/libSystem.B.dylib'
        for symbol in _posix_spawn _waitid _kevent _recvmsg _sendmsg; do
            grep -Fx "$symbol" <<<"$("$nm_bin" -uj "$image")"
        done
        ;;
    linux-x86_64|linux-arm64)
        machine=X86-64
        if [[ $target == linux-arm64 ]]; then machine=AArch64; fi
        readelf -Whl "$image" | awk -v cpu="$machine" '/Machine:/ {arch=$0 ~ cpu}
            /Type:/ {exe=$2=="EXEC"} /INTERP|DYNAMIC/ {dyn=1} END {exit !arch || !exe || dyn}'
        test -z "$(nm -u "$image")"
        ;;
    *) exit 64 ;;
esac
"$nm_bin" -g --defined-only -j "$image" | grep -Ex '_?hirsel_core_exec_main'
"$nm_bin" -uj "$image" | awk '/^_?hirsel_/ {print; exit 1}'
strings -a "$image" | awk '/lib(crypto|ssl)\.(a|so|dylib)|__rust_|rust_eh_personality|_ZN.*17h[0-9a-f]{16}E|\.rlib|\/rustc\/|^_?((OPEN|LIBRE)?SSL_|EVP_|CRYPTO_|HMAC_)/ {print; bad=1} END {exit bad}'
echo "$target $(stat -c%s "$image") bytes, no unresolved Hirsel, Rust or external TLS linkage markers"
sha256sum "$image"
