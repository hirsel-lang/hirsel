# ChaCha20-Poly1305 packets

Hirsel has two implementations of the RFC 8439 AEAD. The runtime one protects TLS
records and QUIC packets and stands behind `secret.aead_seal` and
`secret.aead_open`. `std.tls_aead` is the one written in Hirsel, over ordinary
byte lists. This workload compares both with
[libsodium 1.0.23](https://github.com/jedisct1/libsodium/tree/b31e16007ab367999aa20228e6e47bb069dd0693)
on the same packets.

## Rows

A row is named `GROUP-OPERATION-SIZE`.

| Part | Values |
|---|---|
| Group | `runtime` for the runtime AEAD, `std` for `std.tls_aead` |
| Operation | `seal`, `open` (checks the tag, then decrypts), `mac` (`std` only, Poly1305 alone) |
| Size | 0 and 16 bytes for the cost of a packet, 64, 1,200 for a QUIC packet, 16,384 for a TLS record, 1,048,576 for bulk |

Rows up to 64 bytes report per packet, the others per byte. Each round handles a
batch of at most 64 packets and at most 1 MiB, with a new nonce for every packet
as TLS 1.3 derives it. Associated data is 13 bytes, or 5 for 16,384 and 12 for
1,048,576. Keys, nonces, associated data, input and output buffers exist before
the window opens. The runtime writes into the caller's buffer, as libsodium does.
`std.tls_aead` returns a new list for every packet, and that list is part of its
time.

## Reproduce

Select `--rows tls-chacha20-poly1305` in the portable runner. Setup needs a C
compiler, GNU Make, curl, tar and sha256sum. It downloads the pinned libsodium
source, checks [libsodium.sha256](libsodium.sha256) and builds it with its own
`configure` and `-O3 -DNDEBUG -march=x86-64-v3`. The library picks its kernels
when it starts. `./peer features` prints what it found on the processor.

To run the oracle from the repository root:

```bash
src=$PWD/tools/perf/portable/workloads/tls-chacha20-poly1305
out=$(mktemp -d)
"$HIRSEL" build "$src/hirsel" --release --frozen --package-store core/vendor \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
  --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$src/Makefile" check
(cd "$out" && ./hirsel run runtime seal 1200 160 && ./peer run . seal 1200 160)
```

## Corpus and checks

SplitMix64 from seed `0x43484132` fills `stream.bin` with a 32-byte key, a
12-byte nonce, 64 bytes of associated data and 1 MiB of text.
[corpus.sha256](corpus.sha256) pins it.

`check SEED COUNT` draws `COUNT` packets with random keys, nonces, lengths and
associated data. Both Hirsel implementations seal each packet and must agree, then
open it. A changed tag, changed ciphertext, changed associated data and a packet
that is too short follow. Both must refuse each of them without giving out text. The program prints one SHA-256 over all nonces, ciphertexts and
tags. `make check` compares that line with the one from libsodium and with
[answers.txt](answers.txt).

A measured run prints the SHA-256 of its last round and a running sum over a word
of every packet. `workload.json` pins both, and both sides must print the same.

The law in [laws.hirsel](hirsel/laws.hirsel) runs the RFC 8439 section 2.8.2
packet through the functions that the rows time.
