# XZ decoding with LZMA2

Compare [archive.xz.decode](https://github.com/hirsel-lang/archive/blob/137b90a03fa11154dee9bf072e259c1fad294432/xz.hirsel)
with [liblzma 5.8.5](https://github.com/tukaani-project/xz/tree/4ff438ec456af147cd881dc2e168c7d555ef5b51).
The workload has its own lock and vendor directory because its archive revision
adds a per-block dictionary cap. Both engines target x86-64-v3. The static
library and C driver use `cc -O3 -DNDEBUG -march=x86-64-v3`.

## Reproduce

From the repository root, use a fresh output directory and a release kit.

```bash
w="$PWD/tools/perf/portable/workloads/xz_lzma2_decode"
out=$(mktemp -d)
"$HIRSEL" build "$w/hirsel" --release --frozen --package-store "$w/vendor" \
    --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
    --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

The first peer build fetches the exact commit into an empty directory.
A populated mine peer cache can supply the executable and upstream fixtures
when the driver, build recipe and cached digests match. The portable runner
invokes the same check during setup. Use `--rows xz_lzma2_decode` for all
four rows or append `/text`, `/structured`, `/binary` or `/mixed`.

## Corpus and oracle

[The peer](peer.c) advances one SplitMix64 sequence from `0x585a4c5a`.
Each row has 8 MiB of plaintext. In order, the rows contain generated Hirsel
source, newline-delimited JSON module records, ELF-like instruction blocks
with varying offsets and the same kind of blocks interleaved with 512 KiB
of random bytes at a time. The encoder uses preset 1 with a 4 MiB dictionary
and preset 6 with an 8 MiB dictionary on each buffer. Every stream has one
LZMA2 filter and CRC64. The generator walks both mixed streams to require
at least one stored chunk and one range-coded chunk in each.

[The SHA-256 list](corpus.sha256) covers the four plaintexts, eight encoded
streams and eight invalid or over-limit inputs. The upstream
[format cases](https://github.com/tukaani-project/xz/blob/4ff438ec456af147cd881dc2e168c7d555ef5b51/tests/files/README)
cover bad magic, CRC32 and CRC64 mismatches, an illegal LZMA end marker,
a missing LZMA2 end marker and a truncated footer. Two variants of text-6
corrupt the initial range byte or declare a 12 MiB dictionary with a
recomputed block header CRC32.

Both sides cap output at 8 MiB. Hirsel accepts at most an 8 MiB dictionary
per block. The peer allows 9 MiB of decoder memory including bookkeeping,
which admits 8 MiB and refuses the next dictionary size, 12 MiB. Setup
requires `WindowLimit` and `LZMA_MEMLIMIT_ERROR` for that stream.
Both sides must verify the entire input including the index and footer.
The peer compares each result with the original input and writes its full
plaintext as a reference. Hirsel compares every byte with those references.
Both transcripts must equal [the peer's answers](answers.txt), including
all eight refusals. [Package tests](hirsel/laws.hirsel) use a hand-built
stored block carrying the CRC-64/XZ check string `123456789`, with valid
block headers for both sides of the dictionary limit.

## Measurement

Each process loads both compressed inputs and the expected plaintext before
enabling the counters. One thread decodes level 1 then level 6 and retains
both outputs. Liblzma receives caller-allocated output buffers. Hirsel
allocates its returned bytes inside `decode`. Each timed call includes XZ
framing, LZMA2 decoding and integrity checks. The monotonic clock and the
acknowledged perf control window exclude startup, compression, file I/O,
hashing and the final full-buffer comparisons. The denominator is 16 MiB
of decoded output per sample. A sample with a mismatched byte fails.

## Smoke measurements on 2026-12-29

The two engines used CPU 10 on the same Core i9-13900. The portable rows
select one CPU with `taskset -c {cpu}`. These manual runs used the shared
Hirsel kit `243a7f4e4a1d802670a5996f8b933bb875595ead`, GCC 15.2.0 and
`setarch x86_64 -R`. One warm-up pair preceded five pairs per row. The
first engine alternated each round. FIFO-controlled `perf stat -D -1`
recorded user instructions and cycles with 100% P-core coverage. The Atom
events were uncounted. All samples passed the byte checks.

The table reports medians per pair of streams after the library change.
The host was shared and one-minute load ranged from 23.88 to 24.93.
The run did not establish the mine's idle, drift and freshness requirements.
These numbers carry no qualification or wall-time speedup claim.

| Input | Engine | Instructions | Cycles | Median ms | Range ms |
|---|---|---:|---:|---:|---:|
| Text | Hirsel | 1,444,569,998 | 579,128,799 | 355.097 | 325.884–403.383 |
| Text | liblzma | 781,003,769 | 450,306,580 | 266.809 | 260.752–348.063 |
| Structured | Hirsel | 1,443,540,488 | 583,991,511 | 355.233 | 329.229–482.960 |
| Structured | liblzma | 779,268,906 | 495,234,245 | 320.674 | 275.995–379.058 |
| Binary | Hirsel | 1,687,819,907 | 603,990,793 | 353.873 | 330.069–449.783 |
| Binary | liblzma | 973,549,970 | 459,016,279 | 283.436 | 266.121–305.987 |
| Mixed | Hirsel | 1,206,256,762 | 405,552,453 | 245.958 | 229.040–264.467 |
| Mixed | liblzma | 688,404,799 | 321,080,405 | 205.129 | 196.451–236.704 |

## Range decoding

On the initial [archive revision](https://github.com/hirsel-lang/archive/blob/301d0218639fe4ccf0ce997cf1846ed56afcaa09/lzma2.hirsel#L210),
`hirsel prof exec` put 25 of 26 binary samples in `compressed`. The
ordinary literal bit loop calculated both possible probability updates
and selected one for every bit. Its six copies across the bit trees now
share [one rounded update](https://github.com/hirsel-lang/archive/blob/137b90a03fa11154dee9bf072e259c1fad294432/lzma2.hirsel#L99).
The archive law checks both transitions for every probability from 0 to
2048. The original smoke medians were 1,564,646,553 instructions for text,
1,564,053,016 for structured, 1,827,709,263 for binary and 1,312,143,564
for mixed. The new build retired 7.65–8.07% fewer instructions in these runs.

For a separate profile, CPU 0 on a second machine ran the same two images
on the digest-checked binary inputs. Ten FIFO-controlled `perf record`
captures per engine sampled user instructions at periods between 6.0 and
6.4 million. Of 1,653 Hirsel samples, 1,634 mapped to LZMA2 and 19 to the
XZ container. The [literal bit loop](https://github.com/hirsel-lang/archive/blob/137b90a03fa11154dee9bf072e259c1fad294432/lzma2.hirsel#L213)
alone accounted for 712 samples at image offsets `0x16cc0..0x16d5b`.
Liblzma had 1,123 of 1,131 samples in `lzma_decode`. Its
[x86-64 bit tree](https://github.com/tukaani-project/xz/blob/4ff438ec456af147cd881dc2e168c7d555ef5b51/src/liblzma/rangecoder/range_decoder.h#L594)
unrolls successive bits and preloads both possible next probabilities.
Hirsel still loops per bit with an indexed probability load and bounds
check. Sampling locates the work but cannot assign the entire gap to a
single instruction.

## For Compiler Core

The mine already has the [repeated condition reduction](../../../mine/veins/x64-condition-retested/).
The initial decoder produced `cmp`, `setae`, three conditional moves and
a later `test` of the saved condition before the probability selection.
The existing small program and GCC twin agreed for 1,000,003, 11,000,003
and 21,000,003 iterations on this kit. Its Hirsel loop still materializes
the comparison at `0x7264` and tests it again at `0x7275`.
The revised decoder uses the same flags for all four conditional moves.
It still loads the invariant targets 31 and 2048 from stack slots at
`0x16d25` and `0x16d2c` in the literal loop. Those offsets refer to
the Hirsel image with SHA-256
`10934d98538a0cb1c04cd10af7b062543b7f9d702c2f07f5bd7e6f686641cdd1`.
