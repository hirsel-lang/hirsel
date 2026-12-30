# HTTP/2 HPACK and frame codec

Run `bash hirsel-perf/run --rows h2-hpack-frame-codec` in a portable bundle.
The [four rows](workload.json) need one physical x86-64-v3 core. Setup
builds the [Hirsel consumer](hirsel/main.hirsel) and [nghttp2 peer](peer.c)
and checks their complete outputs before any score is accepted. No socket,
TLS session, registry or Git checkout is needed.

For just the interoperability check, start in this directory with a release
kit and an empty output directory.

```bash
out=$(mktemp -d)
"$HIRSEL" build hirsel --release --frozen --target-cpu x86-64-v3 \
    --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" check
```

## Sources

The [lock](hirsel.lock) pins the archives produced by `hirsel pack .` at
[H2 6.0.0](https://github.com/hirsel-lang/h2/tree/379aa3657360ddeb8c4bb0aaf9474c66644cb611)
and [http_wire 1.0.6](https://github.com/hirsel-lang/http_wire/tree/b0bf291f084ab43df9cb9dbdf85d5b8134ee6d66).
See the [package notices](package/README.md).
The [Makefile](Makefile) checks the source archive digest, generates the
version header and builds [nghttp2 v1.72.0](https://github.com/nghttp2/nghttp2/tree/f3ba7e87e1c7fa901030199c88bb519ce8f56151)
with `cc -O3 -DNDEBUG -march=x86-64-v3` and section garbage collection.
To reproduce the archive, run this from the upstream repository.

```bash
git archive --format=tar.gz f3ba7e87e1c7fa901030199c88bb519ce8f56151 \
    COPYING 'lib/*.h' lib/includes/nghttp2/nghttp2ver.h.in \
    lib/nghttp2_{buf,frame,hd,hd_huffman,hd_huffman_data,helper,mem,rcbuf}.c >nghttp2.tar.gz
```

## What the oracle compares

* The three [RFC 7541 Appendix C.1](https://www.rfc-editor.org/rfc/rfc7541#appendix-C)
  integer examples use the public prefixed integer reader and writer.
  [The fixtures](fixtures/headers.bin.gz) start with all 16 wire blocks from C.2
  through C.6. Each C.2 example starts empty. C.3 through C.6 each share a
  context across their three blocks. For C.5 and C.6, nghttp2 consumes a
  separate size update (`3f e1 01`) to establish the RFC's initial 256 bytes.
* The remaining 3,267 blocks are all 31
  [http2jp nghttp2-change-table-size stories](https://github.com/http2jp/hpack-test-case/tree/8a1406e7d14bfcb6c046021f13cc15cfb162726d/nghttp2-change-table-size)
  in filename and sequence order under [this license](fixtures/LICENSE-hpack-test-case).
  Each story starts empty. The fixture stores the public ordered header lists,
  with the sensitivity bit from each wire representation. Two short cookies
  in story 01 originally lacked the never-indexed flag. The original decode checks
  those flags unchanged. For re-encoding, both implementations receive them
  as sensitive because nghttp2 always marks cookies shorter than 20 bytes
  never indexed.
* [The generator](hirsel/corpus.hirsel) starts SplitMix64 at `0x48324850`.
  It makes 8,192 requests and 8,192 responses on separate contexts, with
  148,224 fields, 12,777,535 raw name and value bytes and 24,576 sensitive
  fields. Each context starts at 4,096 bytes and changes the limit every
  1,024 blocks through 1,024, 0, 4,096, 512, 4,096, 8,192 and 4,096 bytes.
  Every 1,024th block has 48 additional 1 KiB fields.
* Both encoders process the synthetic lists followed by all fixture lists.
  [Both decoders](hirsel/codec.hirsel) compare every ordered name, value and
  sensitivity bit to the inputs on **each** of the two 19,667-block streams.
  After each block both decoder tables must equal that stream's encoder
  table in capacity, resident bytes and every entry newest first. On the
  original 3,283 fixture blocks both decoder tables must agree independently.
* On the synthetic blocks H2 used 109,254 Huffman literals, 54,233 inserts
  and 25,095 dynamic references. The peer used 102,673, 50,162 and 27,774.
  Both used 32,768 static references and finished with six entries across
  the two contexts. Differences in indexing and Huffman tie handling are
  legal. H2 returned 8,796,973 compressed bytes and nghttp2 returned
  8,750,728. Each timed encoder checks its own length after the window.
* The 256 distinct malformed blocks split evenly across invalid Huffman
  padding or EOS, out-of-range indices, oversized table updates and truncated
  integers. H2 checks the four specific errors. nghttp2 returns
  `NGHTTP2_ERR_HEADER_COMP` for all 256. Each input has a fresh decoder.
* [Framing](hirsel/frame.hirsel) uses nghttp2's shared HPACK bytes, a
  16,384-byte frame limit and up to 64 bytes of DATA copied from the block.
  The peer uses nghttp2's frame header packer and unpacker with explicit
  fragmentation. Both reassemble and check every payload and compare all
  serialized frames, including 32 CONTINUATION frames. A separate untimed
  H2 control checks 24 active streams across urgencies 0 through 7,
  non-incremental service to completion and incremental rotation. It makes
  no comparison of scheduler speed or nghttp2 session policy.

### Frozen records

[SHA-256 sums](corpus.sha256) cover the complete transcripts. Integers
are little-endian u32. A blob is a length followed by bytes. A field list
is a count followed by name blob, value blob and one sensitivity byte per
field. Each header input starts with a fresh-context flag and size limit
(`0xffffffff` means unchanged). A fixture inserts the original wire blob
between that pair and the field list. Wire, frame and refusal files are
sequences of blobs. Table files contain resident bytes, capacity and a
field list per block. The synthetic prefixes alone have these digests.

| Record | Bytes including metadata | SHA-256 |
|---|---:|---|
| Header lists | 14,308,159 | `233aad554972e524a1f2cd760693bbaf15e4441a1f84e40dfe4b10f7a58941ea` |
| H2 wire | 8,862,509 | `c8b475d3d4158570cb8802c1dd682b89741d200baae0da6fe03b2ba6621bf785` |
| nghttp2 wire | 8,816,264 | `9ba733f0f0c7a8f180c59ac62f4a66b7b406c66d7865ded8667df76ff5029386` |

## Measurement

The portable FIFO window brackets the operation loop. Both sides preload
the same input bytes, allocate output and scratch buffers and initialize
codecs before enabling counters. Resizes, table mutations and any lazy
internal allocation are included. Decode reuses H2 Fields and scratch.
The C side copies every emitted name and value into reusable storage and
saves spans and flags. Frame includes writing, reading and reassembling.
Refusal runs 16 passes with 4,096 independent decoder states because a
failed inflater cannot process another block. The short refusal window
is sensitive to counter-control overhead and the different state layouts.
The monotonic clocks run inside the acknowledged window. Startup, file
I/O, generation, hashing, full output comparisons and teardown are excluded.

[First-use results and controls](evidence/README.md) used the shared release
kit and GCC 15.2 on a Core i9-13900. Five paired samples followed one warm-up
pair. Medians are per block.

| Operation | H2 instructions | nghttp2 instructions | H2 ns | nghttp2 ns |
|---|---:|---:|---:|---:|
| Encode | 25,288 | 21,428 | 1,104.43 | 1,437.16 |
| Decode | 19,184 | 19,467 | 1,759.46 | 2,812.52 |
| Frame | 1,089 | 538 | 59.73 | 51.83 |
| Refuse | 330 | 422 | 11.91 | 49.82 |

These are from H2 `927556f`. The pinned revision writes a frame header as one
word and one byte. Against H2 `15f0f98`, frame then takes 0.79× the instructions,
and 0.91× the cycles on the i9-13900 and 0.83× on an EPYC 7401P: 1.28× and 1.10×
the peer's (medians of 15 interleaved pairs on busy machines). The other rows
retire the same instructions.

## Profiles and reductions

For a separate repeated profile run, use
`"$HIRSEL" prof exec "$out/hirsel" --set host.prof.cpu_hz=199 --out decode.hprof -- decode profile`.
Use a distinct output file for each mode. The profiles include setup once
and fresh states between batches. Encoding spent 41.0% of cycle weight in
`huffman_encode` and 14.5% computing Huffman lengths. Encoder strategy and
data structure differences prevent attributing the full gap to code generation.

* Decode spent 83.31% in `http_wire.field_coding.decode_symbols`.
  At lines 623–624 the release image emits `movzx r8d,si` at 0x27b94 solely
  to store `r8w` at 0x27bad. The original register remains live for the
  stride. The [existing low-word reduction](../../../mine/veins/x64-qpack-low-word-store/)
  emits the same pair at 0x7447 and 0x7458. GCC stores `dx` directly.
  Its matched slope was 11 instructions per iteration versus H2's reduced
  15. The difference also includes three address and bounds instructions
  specific to the reduction.
* Framing spent 36.84% in `move_bytes`. The [existing long-copy reduction](../../../mine/veins/x64-long-byte-copy/)
  isolates the wide copy loop used for long fragments. Its slopes were
  1,458.95 instructions for Hirsel and 55 for the C twin. The twin calls
  libc, where repeated string operations can move many bytes per retired
  instruction. The reduction covers 8–16 KiB copies. Most frame payloads
  are shorter, so the slope does not predict the full frame ratio.
* The refusal profile includes state setup and teardown. Only the FIFO
  window isolates rejection. No additional compiler defect was isolated.
  The run reports cache and branch misses per block. It makes no claim
  about peak memory, a branch miss rate, or fleet-wide axis coverage.
