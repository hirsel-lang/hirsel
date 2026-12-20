#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "${1:?build directory}"
cc=cc
target=linux-x86_64
if [[ ${2:-} == aarch64 ]]; then
    cc=aarch64-linux-gnu-gcc
    target=linux-arm64
fi
{
    cat "$here"/{abi,crypto,tls}.inc
    for name in big_endian number same; do
        echo '@private_kernel'
        sed -n "/^fn $name(/,/^}/p" "$here"/../adapters/{address,secret}.hirsel
    done
    cat "$here/shared.hirsel"
    sed -n '/^const verify_prefix:/,/^] =/p' "$here/../bare/sign.hirsel"
    cat "$here"/{hello,identity,records,handshake}.hirsel
} | ./rt-build --runtime-build --emit=obj --target="$target" > tls.o
"$cc" -Wl,-z,noexecstack,--defsym,main=hirsel_core_tls_test,-Map,tls.map tls.o runtime.a -pthread -o tls
grep -Fq 'runtime.a(runtime.o)' tls.map
cc -std=c11 -O2 -Wall -Wextra -Werror "$here/peer.c" -o pair
if [[ $target == linux-arm64 ]]; then
    printf '%s\n' '#!/bin/sh' 'exec qemu-aarch64-static -L /usr/aarch64-linux-gnu "$(dirname "$0")/tls"' > endpoint
    chmod +x endpoint
    ./pair "$PWD/endpoint"
    "${3:?native peer executable}" "$PWD/endpoint"
    exit
fi
./pair "$PWD/tls"
# Only the external interop oracle links a third-party TLS library.
cc -std=c11 -O2 -Wall -Wextra -Werror "$here"/peer/{main,tls,hybrid}.c runtime.a \
    -Wl,-z,noexecstack -lssl -lcrypto -o peer
./peer "$PWD/tls"
