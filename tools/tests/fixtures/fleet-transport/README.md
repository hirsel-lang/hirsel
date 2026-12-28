# Fleet path checks

Use disposable private networks and fresh guest images. These checks measure
transport. Fleet enrollment, Store recovery and Front ingress need separate
application evidence. Boat and local KVM verdicts are independent.

## Offline build

Set `IROH` to a verified hirsel-lang/iroh checkout and `HIRSEL` to the
absolute path of the approved private compiler. Follow Iroh's
`tests/relay_isolation/README.md` first, including its compiler digest check,
three executable controls and rejected relay import. Use a new private
`WORK` directory outside the source tree. Run from this repository's root.

```bash
set -eu
export HIRSEL_MAX_JOBS=2 HIRSEL_OFFLINE=1
pin=006705ddb6efe15ac2cc350ede3d5ed668de6b5a
git -C "$IROH" archive "$pin" -- iroh libs/paths libs/nat_traversal libs/path_driver \
  libs/relay_wire libs/relay libs/blake3 libs/relay_transport libs/packet_relay tests/network_lab | tar -xf - -C "$WORK"
patch -d "$WORK" -p1 < tools/tests/fixtures/iroh-quic.patch
store="$PWD/core/vendor"
cp -R tools/tests/fixtures/fleet-transport "$WORK/tests/"
cd "$WORK"
echo 'pkg_v1.Workspace(members:["tests/fleet-transport","tests/network_lab","libs/path_driver","libs/nat_traversal","libs/paths","libs/packet_relay","libs/packet_relay/service","libs/relay_wire","libs/relay","libs/blake3","libs/relay_transport","iroh"])' > hirsel.hdata
"$HIRSEL" lock . --offline --package-store "$store"
"$HIRSEL" test tests/fleet-transport --all --frozen --package-store "$store" \
  --grant Random -j 2 --test-timeout 300 --rerun
"$HIRSEL" build tests/fleet-transport --release --frozen --package-store "$store" \
  --grant ReadOnlyDir=/keys --dir /quota --grant Args --grant Clock --grant Stdout \
  --grant 'Net=UdpBind 0.0.0.0/0 38223-38223;UdpSend 10.77.0.0/16 38222-38222' -o transit
"$HIRSEL" build tests/fleet-transport --release --frozen --package-store "$store" \
  --entry local/fleet_transport@1/main/endpoint --grant ReadOnlyDir=/keys \
  --grant 'Net=UdpBind 10.77.0.0/16 38222-38222;UdpSend 10.77.0.0/16 38223-38223;UdpBind 10.77.0.0/24 38224-38224;UdpSend 10.77.0.0/24 38224-38224' \
  --grant Clock --grant Random --grant Args --grant Stdout -o endpoint
```

The simulator uses negotiated QUIC probes in both orders. It checks the
server timer, refuses a response from a changed address and requires
confirmed traffic on the promoted path. A separate outage case cuts the
relay while another connection continues directly. Run the Fleet witness
fixture to test how correlated losses affect suspicion.

## KVM network

Run QEMU as an unprivileged user with KVM, no disk and no default NIC.
Use a scratch APT configuration with the Ubuntu archive keyring, signed
Noble and Noble updates indexes and private list and cache directories.
Download `qemu-system-x86`, `qemu-system-common`, `qemu-system-data`,
`seabios`, a matching `linux-image` and `linux-modules` pair and missing
shared libraries with `apt-get download`. Extract with `dpkg-deb -x` into
scratch. Include static BusyBox, the decompressed e1000 module, the
program and its ELF loader and libraries in each newc initramfs. Mount
proc, sysfs and devtmpfs in the guest. Record each boot ID and exit code.

Pair e1000 NICs with QEMU socket backends. For guests A and B use
`-netdev socket,id=link,udp=127.0.0.1:B,localaddr=127.0.0.1:A` and swap
the port numbers at the other end. Give every pair unique ports and MACs.
Keep forwarding disabled on transit. Never add routes to the host.

| Leg | First NIC | Second NIC |
| --- | --- | --- |
| Endpoint 1 to transit | 10.77.1.1/24 | 10.77.1.2/24 |
| Endpoint 2 to transit | 10.77.2.1/24 | 10.77.2.2/24 |
| Mixed only, endpoint 1 to endpoint 2 | 10.77.0.1/24 | 10.77.0.2/24 |

Generate independent random 32-byte fixture keys for each run. Give
endpoint N and transit the same file `/keys/N`. In mixed mode give only
the two endpoints a shared `/keys/3`. Transit alone receives an empty
writable `/quota`. Start `transit`, then `endpoint 2` and `endpoint 1`.
Both endpoints open outward. The authenticated phase and sender bind the
synthetic session. Accept matching challenge hashes and 66 admitted and
issued bytes per direction. Require exhaustion, withdrawal, rejection
after reopening the ledger and no further delivery at either endpoint.

For mixed mode append `mixed` to all three commands. The endpoints try
the separate LAN after the first relay exchange. The receiver deliberately
withholds one direct reply. The sender retries the same payload over
transit after 400 ms. Require 132 framed bytes per direction, restored LAN
traffic and a successful direct exchange after relay withdrawal. This
scripted change of route measures a datagram retry. The simulator tests
path selection on a single QUIC stream.

Build the standalone direct probe from [the performance clients](../../../perf/README.md).
It imports no relay package. Give each guest only its own network links.
Use `serve LOCAL PEER` and `send LOCAL PEER`, passing the observed address
after translation. Append `1200` on both ends for full-size datagrams.
Require matching digests and a failed send after listener withdrawal.
For one and two translations, insert two router guests on a third subnet,
apply source translation on the sender side and optional destination
translation on the receiver side. Swap roles and repeat. Check guest
packet counters for each translation, a dropped return packet, and a
one-way length limit that drops the large probe while a small probe succeeds.
