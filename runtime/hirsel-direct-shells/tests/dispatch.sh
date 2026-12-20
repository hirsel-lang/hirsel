#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "${1:?build directory}"
cc=cc
target=linux-x86_64
runner=()
if [[ ${2:-} == aarch64 ]]; then
    cc=aarch64-linux-gnu-gcc
    target=linux-arm64
    runner=(qemu-aarch64-static -L /usr/aarch64-linux-gnu)
fi
mkdir -p files
printf ping > files/ping
cat "$here"/{abi,imports,crypto,host}.inc "$here"/{shared,host,crypto,hkdf,dispatch}.hirsel |
    ./rt-build --runtime-build --emit=obj --target="$target" > dispatch.o
"$cc" -Wl,-z,noexecstack,--defsym,main=hirsel_core_dispatch_test,-Map,dispatch.map dispatch.o runtime.a -pthread -o dispatch
grep -Fq 'runtime.a(runtime.o)' dispatch.map
"${runner[@]}" ./dispatch
echo "RFC 5869, QUIC, ML-KEM-768, TLS, grant refusals and host dispatch passed"
"$cc" -std=c11 -O2 -Wall -Wextra -Werror "$here/grants.c" runtime.a -pthread -Wl,-z,noexecstack -o grants
"${runner[@]}" ./grants
"$cc" -std=c11 -O2 -Wall -Wextra -Werror "$here/directory.c" runtime.a -pthread -Wl,-z,noexecstack -o directory
"${runner[@]}" ./directory
"$cc" -std=c11 -O2 -Wall -Wextra -Werror "$here/resolve.c" runtime.a -pthread -ldl -Wl,-z,noexecstack,--wrap=dlopen -o resolve
"${runner[@]}" ./resolve
