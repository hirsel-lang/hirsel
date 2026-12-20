#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$out"
{
    cat "$src/runtime/tests/store-net/abi.hirsel"
    sed '/^\/\/ RFC 9000/,$d' "$src/runtime/tests/store-net/datagram.hirsel"
    grep '^const request:' "$here/network.hirsel"
    cat "$here/cross.hirsel"
} >cross-unit.hirsel
for arch in x86_64 arm64; do
    cc=gcc
    if [[ $arch == arm64 ]]; then cc=aarch64-linux-gnu-gcc; fi
    "$builder" --runtime-build --emit=obj --target="linux-$arch" <cross-unit.hirsel >"$arch/cross.o"
    "$cc" -static -no-pie -Wl,-z,noexecstack,--defsym,main=hirsel_core_cross "$arch/cross.o" \
        "$libs/libhirsel_rt_linux_$arch.a" "$libs/libhirsel_pq_linux_$arch.a" -o "$arch/cross"
done
./x86_64/cross | "$qemu" -cpu max ./arm64/cross client
echo 'ARM client to x86 server HTTP/1.1 GET 200, QUIC VN, X25519MLKEM768 passed'
"$qemu" -cpu max ./arm64/cross | ./x86_64/cross client
echo 'x86 client to ARM server HTTP/1.1 GET 200, QUIC VN, X25519MLKEM768 passed'
