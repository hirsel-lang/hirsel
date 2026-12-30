# `proxy_protocol_v2_codec`

Pure-Hirsel HAProxy PROXY Protocol v1 and v2 parsing and encoding from
[`hirsel-lang/net_proto`](https://github.com/hirsel-lang/net_proto/tree/f28514ebd4206c365752d69b05953553388ecff1)
(`proxy/v2.hirsel`, `proxy/tlv.hirsel`, `proxy/v1.hirsel`) against
[`misalcedo/ppp`](https://github.com/misalcedo/ppp/tree/9f87faf031b168d69c272fc5c0ab97d37a152654)
v2.3.0 with `crc32c` 0.6.9 (SSE4.2 hardware CRC-32C). The peer is built with
`RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --locked` (`opt-level
= 3`, `lto = "fat"`, `codegen-units = 1`) through the reproducible Makefile.

## Corpus and oracle

The Makefile freezes 262,144 valid headers and 1,024 malformed records from
SplitMix64 seed `0x50505632`. Valid input includes minimal IPv4/TCP and IPv6/TCP
v2 headers, TLS-heavy v2 headers with ALPN, Authority, CRC-32C, Unique-ID, NetNS
and nested SSL version/cipher/CN/signature/key/group TLVs, AF_UNIX and LOCAL
headers, and v1 TCP4, TCP6 and UNKNOWN lines. Negatives cover bad signatures,
version and command nibbles, truncated lengths, malformed CRC-32C, malformed v1
addresses and ports, and trailing data. Records are length-prefixed only in the
corpus files. The bytes passed to each parser are immutable slices in memory.

`make check` runs both implementations over every record, checks exact consumed
length and wire bytes after encode, and requires identical refusal for all
negative records. The recorded oracle output is in `answers.txt` and its digest
is pinned in `answers.sha256`. The corpus file digests are in `corpus.sha256`.

## Timed rows and equal-work contract

- `v2-parse-min` runs 32 passes over 32,768 minimal IPv4/TCP and IPv6/TCP
  headers (1,048,576 parses).
- `v2-parse-heavy` runs 4 passes over 32,768 TLS-heavy headers (131,072 parses)
  with nested SSL TLVs and CRC-32C. Both sides validate CRC-32C (hardware
  SSE4.2 `crc32c` on Rust, `std.crc32c` on Hirsel), UTF-8 on Authority and SSL
  CN, ASCII on NetNS and ASCII SSL sub-TLVs, Unique-ID length bounds, SSL
  reserved flag bits, and duplicate CRC-32C rejection, without allocating a
  parsed TLV list in the hot loop.
- `v2-encode` builds 131,072 v2 wire headers from preloaded structured endpoint
  and TLV descriptors one TLV at a time (`encode_v2_parts` vs
  `ppp::v2::Builder` with zero-copy `WriteToHeader` SSL encoding and hardware
  CRC-32C).
- `v1-parse` parses 131,072 ASCII lines.
- `v1-encode` formats 131,072 parsed v1 endpoints.

Each row preloads records before the timer, excludes process startup, corpus
hashing and oracle digest accounting, and emits a SHA-256 digest, unit count and
kernel nanoseconds.

### Resolution of the 2026-12-29 vs 2026-12-30 peer shift

The original `peer.rs` contained a bit-by-bit `crc32c()` loop. Under
`rustc 1.93.1` (LLVM 21, 2026-12-29) that loop compiled bit-by-bit, leaving
`ppp` at 365.43M instructions / 220.2M cycles on `v2-parse-heavy` (0.178x
cycles). Under `rustc 1.99.0` (LLVM 23.1.1, 2026-12-30) `LoopIdiomRecognize`
synthesized a 256-entry table loop, dropping `ppp` to 53.97M instructions /
58.15M cycles (1.109x cycles). Config epoch 2 replaces the hand-rolled loop with
the `crc32c` 0.6.9 crate (hardware SSE4.2 `crc32b`/`crc32q`), aligns validation
and structured encoding work on both sides, and increases `v2-parse-min` (32x)
and `v2-parse-heavy` (4x) pass counts so single-core perf counters are stable.

## Measured ratios

Measurements were collected on 2026-12-30 with compiler kit
`98a296613334-0f24aaf2-1798587306` and `rustc 1.99.0 (b940084d7 2026-09-28)`,
using 9 alternating pairs (0 dropped) pinned to one core, plus 3 A/A noise pairs
on `v2-parse-heavy`. Ratios are medians of Hirsel divided by `ppp`.

### Intel 13th Gen Core i9-13900 (P-core 2, `cpu_core` 100.00%, `cpu_atom` `<not counted>`)

A/A noise (`v2-parse-heavy`, n=3): 1.0000x instructions, 0.9965x cycles.

| Row | Units | H/Peer instructions | H/Peer cycles | H/Peer branch misses | H/Peer kernel ns |
| --- | ---: | ---: | ---: | ---: | ---: |
| `v2-parse-min` | 1,048,576 | 0.793x | 0.920x | 0.010x | 0.785x |
| `v2-parse-heavy` | 131,072 | 0.916x | 0.867x | 0.107x | 1.029x |
| `v2-encode` | 131,072 | 0.832x | 0.557x | 0.075x | 0.332x |
| `v1-parse` | 131,072 | 0.808x | 0.931x | 1.307x | 1.208x |
| `v1-encode` | 131,072 | 0.590x | 0.621x | 0.694x | 0.729x |

### AMD EPYC 7401P (core 2, 100.00% counter running)

A/A noise (`v2-parse-heavy`, n=3): 1.0000x instructions, 1.0062x cycles.

| Row | Units | H/Peer instructions | H/Peer cycles | H/Peer branch misses | H/Peer kernel ns |
| --- | ---: | ---: | ---: | ---: | ---: |
| `v2-parse-min` | 1,048,576 | 0.793x | 0.653x | 0.006x | 0.703x |
| `v2-parse-heavy` | 131,072 | 0.916x | 0.902x | 0.229x | 1.390x |
| `v2-encode` | 131,072 | 0.832x | 0.638x | 0.364x | 1.287x |
| `v1-parse` | 131,072 | 0.808x | 0.849x | 1.076x | 1.009x |
| `v1-encode` | 131,072 | 0.590x | 0.532x | 0.377x | 0.534x |

## Package

`package/proxy.hpkg` is `hirsel.ai/proxy@1` packed from `hirsel-lang/net_proto`
revision `f28514ebd4206c365752d69b05953553388ecff1`
(`root: sha256:2273c30eac0ab31181b354e461707b474963a741c5a01abe7ea826b29e87f050`).
It has `min_hirsel: 0.5.0` and only the `std@1` toolchain dependency, so no
0.7.0 package is placed in `core/vendor`. `hirsel/laws.hirsel` declares the
package test used by the portable package-law gate.
