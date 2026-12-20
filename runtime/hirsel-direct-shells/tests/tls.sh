#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "${1:?build directory}"
{
    cat "$here"/{abi,crypto,tls}.inc
    for name in big_endian number same; do
        echo '@private_kernel'
        sed -n "/^fn $name(/,/^}/p" "$here"/../adapters/{address,secret}.hirsel
    done
    cat "$here/shared.hirsel"
    sed -n '/^const verify_prefix:/,/^] =/p' "$here/../bare/sign.hirsel"
    cat "$here"/{hello,identity,records,handshake}.hirsel
} | ./rt-build --runtime-build --emit=obj > tls.o
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_tls_test,-Map,tls.map tls.o runtime.a -pthread -o tls
grep -Fq 'runtime.a(runtime.o)' tls.map
cc -std=c11 -O2 -Wall -Wextra -Werror "$here"/peer/{main,tls,hybrid}.c runtime.a \
    -Wl,-z,noexecstack -lssl -lcrypto -o peer
./peer "$PWD/tls"
