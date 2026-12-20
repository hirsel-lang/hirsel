#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$out"
tests=$src/runtime/hirsel-direct-shells/tests
{
    cat "$direct/dispatch.inc" "$tests"/{crypto,tls}.inc
    for name in big_endian number same; do
        echo '@private_kernel'
        sed -n "/^fn $name(/,/^}/p" "$direct/adapters.hirsel"
    done
    cat "$tests/shared.hirsel"
    sed -n '/^const verify_prefix:/,/^] =/p' "$tests/../bare/sign.hirsel"
    sed -n '/^const kdf:/p; /^const wrapping:/p; /^const client_initial:/,/^]$/p' "$tests/crypto.hirsel"
    cat "$tests"/{records,identity}.hirsel
    # Replace the fixture's h2 ALPN list with the longer http/1.1 list.
    sed -e 's/0x00100005/0x0010000b/g; s/rt.global(h2), 5/rt.global(alpn), 11/g; s/len == 5/len == 11/g' \
        -e '/rt.copy(a + 22, rt.global(alpn)/a\        a = a + 6' "$tests/hello.hirsel"
    sed -e '/^fn tls_entry/,$d' -e 's/0x00100005/0x0010000b/g; s/rt.global(h2), 5/rt.global(alpn), 11/g; s/len == 5/len == 11/g' \
        -e 's/big_endian(msg, 2, 9)/big_endian(msg, 2, 15)/; s/send_message(p, 8, 11)/send_message(p, 8, 17)/' "$tests/handshake.hirsel" | sed '$d'
    cat "$here/network.hirsel"
} >network-unit.hirsel
"$direct/core-builder" --runtime-build --emit=obj <network-unit.hirsel >network.o
gcc -no-pie -Wl,-z,noexecstack,--defsym,main=hirsel_core_loopback network.o "$direct/current/libhirsel_direct_network_v1.a" -pthread -o network
./network
echo 'Hirsel TCP TLS 1.3 X25519MLKEM768, HTTP/1.1 GET 200, unwrap and bad tag, close alerts, UDP QUIC v1 protected Initial passed'
openssl version | grep -F "OpenSSL 3.0.13 "
"$direct/peer" "$direct/tls"
