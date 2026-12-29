# `proxy_protocol_v2_codec`

Pure-Hirsel HAProxy PROXY Protocol v1 and v2 parsing and encoding from
[`hirsel-lang/net_proto`](https://github.com/hirsel-lang/net_proto/tree/97d9a75e85e566a4e123980ca09113e91b0c0433)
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
directory on `bazelbox-05`. The second build used `--prof-markers
--emit-evidence --json` and reproduced the release image byte-for-byte,
SHA-256 `1a84513905ac99e3c929279ccb546a5fc8dcf055e60d05a174e6a1ce8077f50b`.
Normalized output digests remained identical across all five rows.

## Measured ratios and mining

Measurements were collected on 2026-12-29 on `bazelbox-04`, an Intel 13th Gen
Core i9-13900. The timed engines were pinned to P-core `0` from the available
P-core set `0-15`, with the governor changed from `powersave` to `performance`
and restored by an exit trap. The shared kit was
`fcc8b97becbd92025af64ce5acb553a8cbf09b818eb4b90e4498e147c957c2a7`,
`rustc 1.93.1 (01f6ddf75)`, and every counter row reported `100.00%` on
`cpu_core` with `cpu_atom` `<not counted>`. Ratios below are medians of pairs
0 through 5, with Hirsel divided by `ppp`.

| Row | Units | H/Peer instructions | H/Peer cycles | H/Peer branch misses | H/Peer kernel ns |
| --- | ---: | ---: | ---: | ---: | ---: |
| `v2-parse-min` | 32,768 | 5.303x | 6.403x | 1.580x | 6.465x |
| `v2-parse-heavy` | 32,768 | 0.512x | 0.207x | 0.004x | 0.207x |
| `v2-encode` | 131,072 | 0.938x | 0.407x | 0.955x | 0.408x |
| `v1-parse` | 131,072 | 1.596x | 2.005x | 1.506x | 2.006x |
| `v1-encode` | 131,072 | 0.720x | 0.858x | 0.895x | 0.859x |

`hirsel prof exec --pmu instructions` on the evidence twin, with a 64-pass
profile mode, attributed the binary rows to `parse_v2` and its endpoint helper,
the heavy row to `parse_tlvs` and `parse_ssl_tlv`, and the text rows to
`parse_v1`, `parse_v1_ip6`, `parse_ip` and `format_v1_line`. The paired
disassembly reproduced two existing open veins. `parse_tlvs` materializes the
`list.slice` value before TLV dispatch, extending `slice-header-stores`, and
`parse_v2_with_limits` stores the unchanged input view around the TLV call,
extending `unchanged-view-copied-back`. Both veins already have registered
probes in `tools/perf/mine/defect_probes.hirsel`. No new vein or probe was
isolated. The remaining heavy-row cost is dominated by the package's typed TLV
construction, UTF conversion and list allocation, rather than a distinct
compiler pattern.

## Package

`package/proxy.hpkg` is `hirsel.ai/proxy@1` packed from net_proto revision
`97d9a75e85e566a4e123980ca09113e91b0c0433`. It has `min_hirsel: 0.5.0` and only
the `std@1` toolchain dependency, so no 0.7.0 package is placed in `core/vendor`.
`hirsel/laws.hirsel` declares the package test used by the portable package-law
gate.
