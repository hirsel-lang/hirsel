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

## Decode results

On 2026-12-30, nine alternating pairs per row were pinned to core 2 on one AMD
box and one Intel box. These are median `kernel_ns` timings. The `check` pass
compares exact bytes, declared lengths, all fault classes and destination
rollback outside the timed loops.

| CPU | Row | Hirsel | `google/snappy` | Hirsel / peer |
| --- | --- | ---: | ---: | ---: |
| AMD | decode-into | 107.852 ms | 96.614 ms | 1.116x |
| AMD | decode | 121.737 ms | 109.880 ms | 1.108x |
| Intel | decode-into | 117.194 ms | 107.506 ms | 1.090x |
| Intel | decode | 124.813 ms | 104.525 ms | 1.194x |
