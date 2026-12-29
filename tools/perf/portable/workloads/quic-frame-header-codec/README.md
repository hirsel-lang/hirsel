# QUIC packet headers and frame codec

Run `bash hirsel-perf/run --rows quic-frame-header-codec` in a portable
bundle on a physical x86-64-v3 P-core. This is a plaintext codec workload.
It uses synthetic bytes in memory and has no network, packet protection,
connection state, loss timer or file transfer. CRYPTO is a frame type whose
payload here is opaque synthetic data.

For the offline oracle alone, run the following from the repository root.
Use the shared release kit and put the outputs outside the checkout.

```bash
w=$PWD/tools/perf/portable/workloads/quic-frame-header-codec
out=$(mktemp -d)
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --package-store "$PWD/core/vendor" --rebind-dir "d=$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

## Source pins

[Source digests](sources.sha256) cover both local archives.
[Hirsel QUIC 4.0.0](https://github.com/hirsel-lang/quic/tree/30079f381c2cc36ecaa2fdc02aaaa92dd1959e85)
is the root package packed at that commit, including its dependency closure.
The [lock](hirsel.lock) pins the package roots.
[ngtcp2 v1.27.1](https://github.com/ngtcp2/ngtcp2/tree/5fcdec946ee8d1dcf1ebb55cb71ae6d228e28d5e)
supplies the [C source fixture](fixtures/ngtcp2-1.27.1.tar.gz). The Makefile substitutes
the version header and links only the used sections. Both MIT notices are
in [package](package/). To reproduce the C archive from that repository, run

```bash
git archive 5fcdec946ee8d1dcf1ebb55cb71ae6d228e28d5e COPYING \
    lib/includes/ngtcp2/{ngtcp2.h,version.h.in} \
    lib/ngtcp2_{buf,cid,conv,macro,mem,net,path,pcg,pkt,pq,str,unreachable,vec}.h \
    lib/ngtcp2_{pkt,conv,cid,str,vec,unreachable}.c | gzip -n >ngtcp2-1.27.1.tar.gz
```

## Wire fixtures and comparison

[The generator](corpus.c) uses SplitMix64 seed `0x51554943`. Each file
has a little-endian u32 count followed by u32 lengths and their wire bytes.
[Input SHA-256 digests](corpus.sha256) include these envelopes.

* 8,192 datagrams contain 32,768 packets and 25,119,495 wire bytes. Each
  coalesces Initial, 0-RTT, Handshake and 1-RTT in that order with a shared
  destination ID. Packet numbers occupy 1–4 bytes. Initial tokens have
  0, 8 or 16 bytes. Short headers vary the spin and key phase bits.
* 32,768 corresponding payloads contain 24,226,575 bytes and 134,350 frames.
  They cover STREAM, CRYPTO, ACK, ACK with ECN, MAX_DATA, MAX_STREAM_DATA,
  NEW_CONNECTION_ID, PATH_CHALLENGE, PATH_RESPONSE, DATAGRAM, PING and
  PADDING. Each payload has at most one ACK, with four inclusive ranges.
  The 8,193 ACKs contribute 32,772 ordered ranges.
* 64 short headers each carry eight fixed controls. One clears the fixed
  bit. Four omit the last byte of a 1, 2, 4 or 8 byte MAX_DATA varint. The
  others have an ACK gap underflow, an unknown frame type or a STREAM
  length beyond the payload. Using short headers avoids an enclosing
  packet length error masking the expected frame refusal.

[The Hirsel oracle](hirsel/oracle.hirsel) checks every packet against its
separate payload and consumes frames written by `ngtcp2_pkt_encode_frame`.
It re-encodes each using `write_frame` or `write_ack_ranges`. [The C
peer](peer.c) decodes both the original and the Hirsel output with
`ngtcp2_frame_decoder_decode`. Setup requires byte-identical framed
payloads and compares all three ordered field transcripts with `cmp`.
These transcripts include every header and open-header field, all span
offsets and lengths, referenced bytes, each frame's discriminant and
fields, inclusive ACK tuples largest first, ECN counts and packet boundaries.
The timed sums are additional checks that both engines consumed the same work.

The ngtcp2 header functions stop at the packet number. The adapter checks
the coalesced destination, reads the number with `ngtcp2_get_pkt_num` and
derives spans, spin and key phase from the wire layout. A short packet
inherits v1 from the fixture because no version is on the wire. Hirsel uses
`read_header`, `read_coalesced_header` and `read_open_header`. Its frame
reader checks packet context and writes absolute ranges into a caller list.
The C decoder returns a tagged union and relative ACK gaps. The adapter
calls `ngtcp2_pkt_validate_ack` and expands the gaps. The C fixed-bit flag
is a caller decision. Each control must produce its expected class in both
engines, either fixed-bit refusal or frame encoding refusal, including
ngtcp2's separate ACK validation error. Native error numbers differ.

## Measurement

Each [row](workload.json) preloads immutable input slices and reserves its
scratch space. Encoding also predecodes the frames and prepares a reusable
output buffer. Both engines use the same pass counts and checksums.
Acknowledged perf FIFO commands surround the computation. Monotonic time
is read inside that window. Startup, file I/O for fixtures, hashing, oracle
comparisons, checking the final output buffer and sampling occur separately.
Hirsel uses `--release --target-cpu x86-64-v3`. The peer uses
`cc -std=c11 -O3 -DNDEBUG -march=x86-64-v3` with section garbage collection.
One operation is a header, an ordered frame including its ranges, or a control.

See the [first-use measurements and compiler findings](evidence/README.md).
