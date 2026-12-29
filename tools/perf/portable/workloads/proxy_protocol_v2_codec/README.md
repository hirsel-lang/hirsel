# `proxy_protocol_v2_codec`

Pure-Hirsel HAProxy PROXY Protocol v1 and v2 parsing and encoding from
[`hirsel-lang/net_proto`](https://github.com/hirsel-lang/net_proto/tree/3bee1c98e152028e0d11528146e0abb6161bdc87)
(`proxy/v2.hirsel`, `proxy/tlv.hirsel`, `proxy/v1.hirsel`) against
[`misalcedo/ppp`](https://github.com/misalcedo/ppp/tree/9f87faf031b168d69c272fc5c0ab97d37a152654)
v2.3.0. The peer is built with `rustc --edition 2021 -C opt-level=3 -C lto=fat
-C codegen-units=1 -C target-cpu=x86-64-v3` through the reproducible Makefile.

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

## Timed rows

- `v2-parse-min` parses the minimal IPv4 and IPv6 headers.
- `v2-parse-heavy` parses nested TLVs and verifies CRC-32C.
- `v2-encode` builds v2 wire headers from the parsed records.
- `v1-parse` parses the ASCII corpus.
- `v1-encode` formats the parsed v1 endpoints.

Each row preloads records before the timer, excludes process startup, corpus
hashing and oracle digest accounting, and emits a SHA-256 digest, unit count and kernel nanoseconds. The
measurement run uses interleaved pairs on one pinned P-core and checks that the
atom PMU is not counted.

The release image and the evidence twin were built twice in the same output
directory on `bazelbox-04`. The second build used `--prof-markers
--emit-evidence --json` and reproduced the release image byte-for-byte,
SHA-256 `c4e332e5bed220bc21426510bade3f86af81660117d3f942db3f182dc8bc5781`.
Normalized output digests remained identical across all five rows.

## Measured ratios and mining

Measurements were collected on 2026-12-29 on `bazelbox-04`, an Intel 13th Gen
Core i9-13900. The timed engines were pinned to P-core `0` from the available
P-core set `0-15` (governor `powersave`). The shared kit was
`243a7f4e4a1d802670a5996f8b933bb875595ead`,
`rustc 1.93.1 (01f6ddf75)`, and every counter row reported `100.00%` on
`cpu_core` with `cpu_atom` `<not counted>`. Ratios below are medians of pairs
0 through 5, with Hirsel divided by `ppp`.

| Row | Units | H/Peer instructions | H/Peer cycles | H/Peer branch misses | H/Peer kernel ns |
| --- | ---: | ---: | ---: | ---: | ---: |
| `v2-parse-min` | 32,768 | 1.256x | 1.775x | 1.049x | 1.788x |
| `v2-parse-heavy` | 32,768 | 0.468x | 0.178x | 0.004x | 0.178x |
| `v2-encode` | 131,072 | 0.795x | 0.335x | 0.654x | 0.343x |
| `v1-parse` | 131,072 | 0.775x | 1.024x | 1.345x | 1.028x |
| `v1-encode` | 131,072 | 0.479x | 0.575x | 0.816x | 0.580x |

`hirsel prof exec --pmu instructions` on the evidence twin, with a 64-pass
profile mode, attributed the binary rows to `parse_v2` and its endpoint helper,
the heavy row to `parse_tlvs` and `parse_ssl_tlv`, and the text rows to
`parse_v1`, `parse_v1_ip6`, `parse_ip` and `format_v1_line`. After adding the
fixed TCP/UDP v2 fast path and eliminating per-call byte-literal signature
allocations, the remaining `v2-parse-min` gap (`1.256x` insns / `1.775x` cycles,
`0.862x` branches) is compiler-owned: 8-byte-per-field `V2Header` layout,
stack-spilled field temporaries before out-slot stores (`x64-spill-beside-free-registers`,
`record-return-copy`, `x64-byte-default-layout`), and out-of-line nested drop
calls on no-payload `V2Endpoint` variants (`scalar-enum-drop-call`). The heavy
row also reproduces `slice-header-stores` and `unchanged-view-copied-back`. All
of these veins already have registered probes in `tools/perf/mine/`.

## Package

`package/proxy.hpkg` is `hirsel.ai/proxy@1` packed from net_proto revision
`3bee1c98e152028e0d11528146e0abb6161bdc87`. It has `min_hirsel: 0.5.0` and only
the `std@1` toolchain dependency, so no 0.7.0 package is placed in `core/vendor`.
`hirsel/laws.hirsel` declares the package test used by the portable package-law
gate.
