# `lz4-block-codec`

Raw LZ4 blocks and dependent 64 KiB blocks with [`hirsel.ai/lz4`](https://github.com/hirsel-lang/formats/tree/main/packages/lz4) (pinned at `5959f6a767f69ea74ea5cc8e34f9b52e06f3ab19`) against [liblz4](https://github.com/lz4/lz4) 1.10.0 (pinned at `ebb370ca83af193212df4dcbadcc5d87bc0de2f0`).

## Equal work

- The peer is `lib/lz4.c`, `lib/lz4hc.c` and `peer.c`, built with `cc -O3 -DNDEBUG -march=x86-64-v3`. liblz4 chooses no code at run time. Hirsel is built with `--release --target-cpu x86-64-v3`.
- Inputs, one output buffer per block (one for all dependent blocks when decoding) and all states exist before the window. Each round of a dependent stream has its own fresh state. At level 12 both sides reuse one state: liblz4 through `LZ4_compress_HC_extStateHC_fastReset`, whose reset is inside the window, like that of `compress_hc_to`.
- Both decoders read liblz4's streams.

| Rows | liblz4 | `hirsel.ai/lz4` | Blocks x rounds |
| --- | --- | --- | ---: |
| `encode-*` | `LZ4_compress_default` | `compress_default_to` | 128 x 8 |
| `encode-hc-*` | level 12, see above | `compress_hc_to` | 32 x 1 |
| `encode-stream-*` | `LZ4_compress_fast_continue` | `stream_encode` | 128 x 8 |
| `decode-*` | `LZ4_decompress_safe` | `decompress_safe_to` | 128 x 16 |
| `decode-stream-*` | `LZ4_decompress_safe_continue` | `decompress_next_to` | 128 x 16 |

## Checks

Setup verifies `corpus.sha256`, then compares every stream that Hirsel encodes byte for byte with liblz4's and decodes both sides' streams with both decoders back to the input. Each timed run compares sizes and digests of all results outside the window.

`damage.bin` holds 28,923 blocks with liblz4's verdict and output: every prefix and every single flipped bit of four blocks, every output size up to 1 KiB, and matches of 4 to 20 bytes at each distance from the end of the block. Both sides must agree on all but one class. liblz4 accepts a match distance of zero, which the format forbids. Hirsel refuses it, and the 55 such blocks are counted apart.

`hirsel/laws.hirsel` checks the driver's own loop against two blocks encoded by hand.

## Inputs

`corpus.c` writes four 8 MiB files from SplitMix64 seed `0x4c5a3431`. The ratios are liblz4's, beside those for 8 MiB of real data of the same kind.

| File | Content | Default | Level 12 | Real data | Default | Level 12 |
| --- | --- | ---: | ---: | --- | ---: | ---: |
| `logs.raw` | JSON log lines | 3.49 | 4.75 | a system journal as JSON | 5.70 | 8.23 |
| `source.raw` | Source text | 2.72 | 4.68 | this repository's Hirsel sources | 2.62 | 3.58 |
| `columns.raw` | Columns of integers with short runs | 2.98 | 3.22 | relocation tables of shared libraries | 3.13 | 3.63 |
| `noise.raw` | Incompressible frames | 1.00 | 1.00 | compressed files | 1.02 | 1.02 |
