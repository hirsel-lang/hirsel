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
cat "$here"/{abi,imports,crypto,host}.inc "$here"/{shared,host,crypto,hkdf,process,dispatch}.hirsel |
    ./rt-build --runtime-build --emit=obj --target="$target" > dispatch.o
"$cc" -Wl,-z,noexecstack,--defsym,main=hirsel_core_dispatch_test,-Map,dispatch.map dispatch.o runtime.a -pthread -o dispatch
grep -Fq 'runtime.a(runtime.o)' dispatch.map
"${runner[@]}" ./dispatch
echo "RFC 5869, QUIC, ML-KEM-768, TLS, schedule retirement, virtual stops, grant refusals and host dispatch passed"
cp "$here/../../../crates/hirsel-core-rt/testdata/tls/ca.pem" ca.pem
cp "$here"/../../../core/core/tests/vectors/hse1/hse1-* .
cp -r "$here/../../../crates/hirsel-core-rt/testdata/tls/server" .
cc -std=c11 -O2 -Wall -Wextra -Werror "$here/tls_request.c" -lssl -lcrypto -o tls_request
cc -std=c11 -O2 -Wall -Wextra -Werror "$here/tls_ticket_peer.c" -lssl -lcrypto -o tls_ticket_peer
"$cc" -std=c11 -O2 -Wall -Wextra -Werror "$here/tls_tickets.c" capabilities.o kernel.o core.o platform.o -pthread \
    -Wl,-z,noexecstack,--wrap=hirsel_core_host_clock_gettime -o tls_tickets
"${runner[@]}" ./tls_tickets
"$cc" -std=c11 -O2 -Wall -Wextra -Werror "$here/exchange.c" capabilities.o kernel.o core.o platform.o -pthread \
    -Wl,-z,noexecstack,--wrap=hirsel_core_host_getrandom -o exchange
"${runner[@]}" ./exchange
jq -er '.testGroups[0] | .privateSeed + .publicKey + .tests[0].sig' \
    "$here/../../../core/core/tests/vectors/mldsa65/mldsa_65_sign_seed_test.json" | xxd -r -p > mldsa.vector
cp "$here/../../../core/core/tests/vectors/mlkem/keygen.bin" mlkem.vector
for probe in grants telemetry resource terminal places directory shared udp sign agree mlkem argon2 hmac cred hse1 scram tls_connect tls_live; do
    "$cc" -std=c11 -O2 -Wall -Wextra -Werror "$here/$probe.c" runtime.a -pthread -Wl,-z,noexecstack -o "$probe"
    "${runner[@]}" "./$probe"
done
"$cc" -std=c11 -O2 -Wall -Wextra -Werror "$here/volume.c" capabilities.o kernel.o core.o platform.o -pthread \
    -Wl,-z,noexecstack,--wrap=hirsel_core_host_fstatfs,--wrap=hirsel_core_host_statx,--wrap=fopen -o volume
"${runner[@]}" ./volume
"$cc" -std=c11 -O2 -Wall -Wextra -Werror "$here/resolve.c" runtime.a -pthread -ldl -Wl,-z,noexecstack,--wrap=dlopen -o resolve
"${runner[@]}" ./resolve
"$here/resolver.sh" "$PWD" "${2:-}"
