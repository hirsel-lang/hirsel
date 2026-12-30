# TZif parsing and time zone conversion

The Hirsel driver calls `parse`, `offset_at`, `to_local` and `from_local` from
[hirsel-lang/formats](https://github.com/hirsel-lang/formats/tree/c483133124b7299db92b09b952e5bafb1eea8ff3/packages/tz).
[zone.hirsel](hirsel/zone.hirsel), [tzif.hirsel](hirsel/tzif.hirsel) and
[posix.hirsel](hirsel/posix.hirsel) are verbatim under the [MIT license](hirsel/LICENSE).
The driver supplies the TZif bytes, so the embedded database and its loader
are outside this package.

The [Rust driver](peer.rs) calls `TimeZone::tzif`, `to_offset`, `to_datetime`
and `to_ambiguous_timestamp` in [Jiff 1.1.1](https://github.com/BurntSushi/jiff/tree/eaac039b8afb99d2a774661e63bc4ffac53f27a4).
The [Makefile](Makefile) checks both [crate hashes](sources.sha256) and both
Git revisions. It compiles the driver with `rustc --edition 2021 -C opt-level=3
-C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`. Both libraries use
their declared edition 2024 with the same optimization and target flags.

## Reproduce

From the repository root on x86-64-v3 Linux, use a release kit, GNU Make,
curl, tar, rustc with edition 2024 support and OpenSSL libcrypto.

```sh
w="$PWD/tools/perf/portable/workloads/tzif-zone-resolve"
d=$(mktemp -d)
hirsel build "$w/hirsel" --release --frozen --package-store core/vendor \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
  --dir "$d" -o "$d/hirsel"
make -C "$d" -f "$w/Makefile" check
hirsel test "$w/hirsel" --frozen --package-store core/vendor --grant Fs
```

In a portable bundle run `bash hirsel-perf/run --prepare --rows tzif-zone-resolve`
and `bash hirsel-perf/run --measure --rows tzif-zone-resolve` on a P-core.
The portfolio ID is `tzif_zone_resolve`.

## Inputs and exact answers

[zones.bin](zones.bin) freezes the public-domain IANA 2026f data from
`/usr/share/zoneinfo` (rearguard, posix_only). Each of the 64 records has a
u16 name length, a u32 payload length, the UTF-8 name and the original TZif
bytes. There are 61 version 2 and three version 3 payloads. Concatenating the
valid payloads in order gives SHA-256
`34f40b37b1afbe6a51647d84a07638735504132db06e859a81bac09635234660`.
Three u32-length-prefixed rejection cases follow. New York has bad magic,
Los Angeles ends just before the counts, and Chicago's POSIX footer specifies
month zero between intact newlines.

[corpus.hirsel](hirsel/corpus.hirsel) writes 262,144 records to `queries.bin`.
Each has a u32 zone index, independent i64 UTC and wall seconds from the Unix
epoch and u32 nanoseconds. Wall seconds encode civil fields at offset zero.
The first eight fix gaps and folds in New York, Berlin and Lord Howe, a
quarter-hour zone in Chatham, the skipped day in Apia, and both New York
transitions in 2100. The rest draw four SplitMix64 words per record from
seed `0x545a4946` over 1900–2100. Zone 59, Antarctica/Troll, starts on
2005-02-12 because its earlier `-00` offset is unspecified. SHA-256 for the
query array and the entire framed zone file is in [corpus.sha256](corpus.sha256).

Both drivers require the first 64 parses to succeed and the final three to
fail. Each checks [answers.txt](answers.txt) via `make check`. The portable
runner checks the same four SHA-256 values on every sample. Integers in
the framing and answers are little-endian. TZif payloads keep their original
byte order.

| Row | One batch in input order | Encoding of each answer |
|---|---:|---|
| parse | 67 | One byte, 1 for accepted or 0 for rejected |
| offset-at | 262,144 | i32 seconds east of UTC |
| to-local | 262,144 | u16 year, u8 month, day, hour, minute and second, u32 nanoseconds |
| from-local | 262,144 | Byte 1 and one instant, byte 2 and two instants in increasing order, or byte 3 for a gap |

Each instant has i64 floor seconds and a u32 fractional part. Jiff's signed
fraction is normalized before encoding. The civil queries produce 262,117
unique instants, 12 folds and 15 gaps.

## Timed work

Each driver preloads immutable inputs, constructs typed queries and runs an
untimed batch. Query rows also parse the 64 zones before timing. Each timed
batch overwrites a preallocated result vector. The parse row includes
destruction of each parsed zone. The reverse conversion includes constructing
both UTC instants for a fold. The monotonic clock and perf FIFO controls
bracket the batches. Process startup, file reads, input generation, result
serialization, hashing and reporting stay outside the window. Only the final
batch supplies the digest, so the expected value is independent of the batch
count.

## P-core measurements

On 2026-12-30, an i9-13900 P-core (CPU 11) ran the release binaries built with
kit `98a296613334-0f24aaf2-1798587306` targeting `x86-64-v3`, using `hirsel.ai/tz`
at `c483133124b7299db92b09b952e5bafb1eea8ff3` (single-table packed transition
times and `i32` offsets, branchless `base`/`size` binary search, folded
fixed-offset footers, unsigned wall-clock division in `to_local`, and single-pass
pre-reserved parsing).

These are per-column medians of nine interleaved samples after one warm-up
sample. [Raw readings](samples.tsv) exclude warm-ups. Because wall times include
shared-host contention, compare user cycles. Each miss rate divides median
misses by median branches.

| Row | Calls | Hirsel instructions | Hirsel cycles | Hirsel ms | Jiff instructions | Jiff cycles | Jiff ms | Cycles H/J | Miss rate H/J |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| parse | 34304 | 763860036 | 286039770 | 558.862 | 1703748198 | 750486107 | 1568.664 | 0.381× | 0.24% / 0.74% |
| offset_at | 4194304 | 575763854 | 367085767 | 377.160 | 822099198 | 536553520 | 411.983 | 0.684× | 2.68% / 4.10% |
| to_local | 2097152 | 659418752 | 466690828 | 211.653 | 583017321 | 350055095 | 277.184 | 1.333× | 1.57% / 3.96% |
| from_local | 2097152 | 549408410 | 312810525 | 257.859 | 777709938 | 543273655 | 395.178 | 0.576× | 2.28% / 4.17% |

`parse`, `offset_at`, and `from_local` all run in fewer user cycles than Jiff
1.1.1 (0.381×, 0.684×, and 0.576×). In `to_local`, the remaining +116.6M cycle
gap over Jiff is accounted for by `std.time.from_days` in `core/std/time.hirsel`
(28.5% of `to_local` samples / ~128M cycles, with nine signed 64-bit divisions,
14 overflow traps, and an unpredictable month branch vs Jiff's branchless
unsigned 32-bit EAF date conversion).

The outer `taskset` restricted `perf stat` to CPUs 0–15 from
`/sys/devices/cpu_core/cpus`. The inner one pinned each child to CPU 11.
All workload observations matched the expected operation counts and digests,
with 100% counter coverage on `cpu_core` and `<not counted>` on `cpu_atom`.

## Profiles and compiler reproducer

On the same core, `hirsel prof exec ./evidence --set host.prof.cpu_hz=199
--out tz.hprof -- from_local 512` captured 1,279 samples with zero lost or
unresolved. This is below the portfolio target of 2,000. The profile points
to transition search. Of retained self cycles, `std.list.partition_point`
accounted for 41.39%, `before` for 8.05%, `from_local` for 21.99% and
`std.time.days` for 4.94%. Jiff's separate 199 Hz `perf record` run over
256 batches captured 472 samples with none lost. Its TZif
`to_ambiguous_timestamp` accounted for 54.14% of sampled cycles.

| Image | SHA-256 |
|---|---|
| Hirsel release | `2bda8cd8362504ec3dade6a4003ccd5219fb36f8d7249ae5a72162d866c3b549` |
| Hirsel with profiling metadata | `a96424fbbfc0751f9e79a272c5c9be8935beecd3fd4179a6d23f3dfddf455731` |
| Jiff driver | `e127e3737c4936d8ec8e4fe7f8eea770591fdd2b8264ac6c369b1c2ef11707cf` |

The Hirsel images have byte-identical code for `from_local` (0x10860,
1,905 bytes) and `local_type` (0x106a0, 397 bytes). Isolating plain binary
search produced the same compare and branch in Hirsel and GCC. The signed
constant divides in the forward conversion (0xd114 and 0xd132) already have
a [reproducer](../../../mine/veins/x64-signed-constant-divide/).

The new [paired adjustment reproducer](../../../mine/veins/x64-paired-affine-select/)
isolates the March-based year and month adjustment in
[days](../../../../../core/std/time.hirsel#L90). The inlined path branches
at 0x108b8. Its reduced loop uses `jbe` at 0x72dc where GCC 15.2.0 uses
two `cmovbe` instructions at 0x11e2 and 0x11ee. Both values depend on
arithmetic under one condition. At 32,010,003 iterations the median branch
miss counts were 5,604,858 and 5,117 respectively.

Seven pairs per size alternated execution order. Both binaries printed
identical results at 10,003, 16,010,003 and 32,010,003 iterations. The
reproducer counts whole processes and uses slopes to remove fixed costs.
Linearity is the smaller adjacent median delta divided by the larger.

| Metric | Hirsel/GCC slope | Hirsel linearity | GCC linearity |
|---|---:|---:|---:|
| Instructions | 1.060607× | 0.999999827 | 0.999999903 |
| Cycles | 1.067807× | 0.999726867 | 0.999968278 |

Both slopes are within the miner's 1.08× parity band. The branch remains
in the emitted code, so the baseline stays open. This small reduction alone
cannot explain the full workload gap.
