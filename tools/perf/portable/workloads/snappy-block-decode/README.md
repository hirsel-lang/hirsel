# Raw Snappy block decode

This workload compares the bounded pure-Hirsel raw Snappy block decoder with
`google/snappy` 1.3.1 at `9c28114a38866f6deeaa826db918293bc28ae410`.
Both sides use `-O3 -DNDEBUG -march=x86-64-v3` for the C++ peer.

The setup freezes 256 valid raw blocks from SplitMix64 seed `0x534e4150`.
Their uncompressed sizes range from 4 KiB to 1 MiB and total 31,768,576 bytes.
Structured JSON and Parquet-like pages, short offset-1..8 overlap runs,
2-byte and 4-byte copy tags, and random bytes are represented. Another 128
records cover truncated varints and literals, length overflow, output caps,
zero and past-start offsets, and short and overlong output. `corpus.sha256`
pins every generated compressed and uncompressed record.

`make all` builds the pinned peer, regenerates the deterministic packs and
runs the peer oracle. The Hirsel `check` command then checks declared lengths,
exact bytes, all five fault classes, and the unchanged destination prefix.
The four rows time declared length, reused-buffer `decode_into`, fresh `decode`,
and malformed rejection independently. Input loading, hashing, and startup are
outside each timed window.

## P-core results

On 2026-12-29, `bazelbox-05` core 0 ran five interleaved pairs per row with
`taskset -c 0`, `performance` during timing and an exit trap restoring
`powersave`. The kit was `/home/ops/.cache/hirsel/compiler-kit/hirsel` with
SHA-256 `4f5223fe7624b2cebce566fb1b318c3f50caed55d088afd38cf041e00a04ae28`.
Every sample reported 100% `cpu_core` event coverage and `<not counted>` for
both `cpu_atom` events.

Median Hirsel/`google/snappy` ratios were as follows. The instruction and wall
ratios are above one when Hirsel used more work or time.

| Row | Instructions | Cycles | Wall time |
| --- | ---: | ---: | ---: |
| declared-length | 3.066x | 0.968x | 0.241x |
| decode-into | 3.109x | 1.121x | 1.226x |
| decode | 3.332x | 1.285x | 1.440x |
| malformed-reject | 1.450x | 0.928x | 0.504x |

The complete raw counter and JSON receipt is kept at
`target/snappy-block-decode-pcore.tsv` in the checkout used for this run.
