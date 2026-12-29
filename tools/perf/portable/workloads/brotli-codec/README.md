# `brotli-codec`

RFC 7932 Brotli decode and encode (`lgwin = 22`, generic mode, qualities 1, 4, and 6) comparing pure-Hirsel [`hirsel.ai/brotli`](https://github.com/hirsel-lang/formats/tree/main/packages/brotli) (pinned at `81afbfbd9c9e3836fa24539e55a5b371e2e42de0`) against [`google/brotli`](https://github.com/google/brotli) (`v1.2.1`, pinned at `db24a98aed38a16de78cc05ca15cdd8dc2a0d92d`).

## Build and equal work

- **Peer (`brotli`)**: static `libbrotlicommon.a`, `libbrotlidec.a`, `libbrotlienc.a` and `peer.c` compiled with `cc -O3 -DNDEBUG -march=x86-64-v3`. No runtime CPU dispatch (`google/brotli` uses compile-time ISA flags only).
- **Hirsel (`hirsel`)**: `hirsel.ai/brotli` built with `--release --target-cpu x86-64-v3`.
- **Equal work**: input buffers are loaded and output buffers are preallocated before the timed window on both sides. Decode rows feed identical peer-generated bitstreams to `BrotliDecoderDecompress` and `brotli.decode`. Encode rows call one-shot `BrotliEncoderCompress(..., lgwin=22, BROTLI_MODE_GENERIC)` and `brotli.encode` directly into the caller's preallocated buffer and report `compressed_bytes` alongside instructions, cycles, and wall time.
- **Verification**: setup checks `corpus.sha256` over all four raw inputs and six peer streams, cross-decodes every peer stream with Hirsel and every Hirsel stream with peer, enforces `ours_bytes <= 1.03 * peer_bytes` across every encode row, and confirms both decoders reject truncated, bit-flipped, trailing-byte, bad-padding, and large-window streams.

## Corpus (`SplitMix64` seed `0x42524f54`)

`corpus.c` generates four deterministic 8 MiB (`8,388,608` bytes) profiles:

| Profile | Description | Peer q6 ratio | Reference real-file q6 ratio |
| --- | --- | ---: | ---: |
| `web.bin` | HTML, CSS, and JS web bundle | 2.61x (3,209,812 B) | 3.42x (`google/brotli/js/*.js`) |
| `json.bin` | Structured JSON API payloads | 2.86x (2,933,364 B) | 3.33x (historical snapshot of the perf candidate queue) |
| `source.bin` | Multi-language C, Hirsel, and Python source archive | 3.30x (2,541,295 B) | 4.68x (`tools/perf/**/*.hirsel`) / 5.38x (`google/brotli/c/*/*.c`) |
| `binary.bin` | High-entropy binary frames with 64-byte repeating headers | 1.15x (7,269,540 B) | ~1.2x framed compressed telemetry |

## Rows

- **Decode (6 rows, 4 rounds each)**: `decode-web-q6`, `decode-json-q6`, `decode-source-q6`, `decode-binary-q6`, `decode-web-q1`, `decode-web-q4`.
- **Encode (8 rows, 2 rounds for q1 / 1 round for q4 & q6)**: `encode-web-q1`, `encode-web-q4`, `encode-web-q6`, `encode-json-q1`, `encode-json-q4`, `encode-json-q6`, `encode-source-q4`, `encode-binary-q4`.
