# XZ decoding with LZMA2

Compare [archive.xz.decode](https://github.com/hirsel-lang/archive/blob/301d0218639fe4ccf0ce997cf1846ed56afcaa09/xz.hirsel)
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
