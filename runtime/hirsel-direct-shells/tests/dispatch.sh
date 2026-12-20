#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "${1:?build directory}"
mkdir -p files
printf ping > files/ping
cat "$here"/{abi,imports,crypto,host}.inc "$here"/{shared,host,crypto,hkdf,dispatch}.hirsel |
    ./rt-build --runtime-build --emit=obj > dispatch.o
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_dispatch_test,-Map,dispatch.map dispatch.o runtime.a -pthread -o dispatch
grep -Fq 'runtime.a(runtime.o)' dispatch.map
./dispatch
echo "RFC 5869, QUIC, ML-KEM-768, TLS, grant refusals and host dispatch passed"
