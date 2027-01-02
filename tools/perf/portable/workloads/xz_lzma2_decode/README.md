# XZ decoding with LZMA2

Compare [archive.xz.decode](https://github.com/hirsel-lang/archive/blob/76ae7abbc223f03a367600398b1bdc111ab70db5/xz.hirsel)
with [liblzma 5.8.5](https://github.com/tukaani-project/xz/tree/4ff438ec456af147cd881dc2e168c7d555ef5b51).
The workload has its own lock and resolves its archive from `core/vendor` because its archive revision
adds a per-block dictionary cap. Both engines target x86-64-v3. The static
library and C driver use `cc -O3 -DNDEBUG -march=x86-64-v3`. Link-time
optimization changed the peer's cycles by less than 1% on every row.

## Reproduce

From the repository root, use a fresh output directory and a release kit.

```bash
w="$PWD/tools/perf/portable/workloads/xz_lzma2_decode"
out=$(mktemp -d)
"$HIRSEL" build "$w/hirsel" --frozen --package-store core/vendor \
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

These figures use archive [`f1caab73d114`](https://github.com/hirsel-lang/archive/commit/f1caab73d114709d186c75e4e416dff65ecfebfe).
The two engines used P-core CPU 14 on the same Core i9-13900. The portable
rows select one CPU with `taskset -c {cpu}`. These manual runs used Hirsel
compiler `6356fe711a`, GCC 13.3.0 and `setarch x86_64 -R`. Each row has
eleven pairs, and the first engine alternated each round. FIFO-controlled
`perf stat -D -1` recorded user instructions, cycles and branch misses. The
Atom events were uncounted. All samples passed the byte checks.

The table reports medians per pair of streams. The host was shared and the
one-minute load ranged from 8.15 to 8.85. The run did not establish the
mine's idle, drift and freshness requirements. These numbers carry no
qualification or wall-time speedup claim.

| Input | Engine | Instructions | Cycles | Branch misses | Median ms | Range ms |
|---|---|---:|---:|---:|---:|---:|
| Text | Hirsel | 1,435,836,784 | 433,307,965 | 3,184,776 | 110.357 | 106.596–134.424 |
| Text | liblzma | 782,547,453 | 398,461,918 | 2,712,305 | 107.150 | 96.952–131.139 |
| Structured | Hirsel | 1,443,526,699 | 443,020,631 | 3,666,093 | 113.926 | 105.368–142.604 |
| Structured | liblzma | 780,783,217 | 400,240,920 | 2,989,357 | 106.917 | 103.983–123.443 |
| Binary | Hirsel | 1,902,340,507 | 446,860,881 | 1,904,321 | 115.535 | 107.552–134.012 |
| Binary | liblzma | 974,482,032 | 437,871,735 | 1,888,751 | 115.034 | 108.897–132.299 |
| Mixed | Hirsel | 1,334,109,399 | 318,687,925 | 1,314,042 | 83.481 | 79.222–103.784 |
| Mixed | liblzma | 687,889,313 | 311,344,094 | 1,306,438 | 83.925 | 78.284–104.277 |

Hirsel used 1.087, 1.107, 1.021 and 1.024 times the peer's cycles. Its
previous archive revision, `137b90a03fa1`, used 1.379, 1.384, 1.354 and
1.386 times in a separate run on the same machine.

## Range decoding

Each bit depends on the one before it, so the length of that chain sets the
time more than the instruction count does. Liblzma decodes a bit in x86-64
assembly. Its [bit tree](https://github.com/tukaani-project/xz/blob/4ff438ec456af147cd881dc2e168c7d555ef5b51/src/liblzma/rangecoder/range_decoder.h#L594)
reads both possible next probabilities before the bit is known. The
[Hirsel tree step](https://github.com/hirsel-lang/archive/blob/f1caab73d114709d186c75e4e416dff65ecfebfe/lzma2.hirsel#L180) does the same with
conditional moves, and masks its index into one fixed table so that no bit
needs a bounds check.

Not every bit should avoid a branch. Length bits and the top two bits of a
distance slot go the likely way often enough that
[a branch](https://github.com/hirsel-lang/archive/blob/f1caab73d114709d186c75e4e416dff65ecfebfe/lzma2.hirsel#L128) lets the processor run
ahead. Literals, the lower slot bits and the low distance bits do not.

Text and structured input remain 9–11% behind. They decode more matches,
and their branch misses are 17–23% above the peer's.
