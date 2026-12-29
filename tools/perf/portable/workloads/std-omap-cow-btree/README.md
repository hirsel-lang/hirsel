# Persistent ordered maps

Store uses `std.omap` to keep old table versions readable as writes arrive. These
eight rows compare that B+ tree with [imbl 7.1.0](https://github.com/jneem/imbl/tree/62153d98a777e0676876768b79426424c690178b)
using its default Arc-backed `OrdMap`. The two instantiations are `u64` pairs and
owned `Bytes` pairs (`Vec<u8>` in Rust) with 24-byte keys and 64-byte values.

## Reproduce

Select `--rows std-omap-cow-btree` in the portable runner. Setup needs GNU Make,
rustc, curl, tar and sha256sum. The first build fetches the pinned imbl source
and its dependencies from GitHub and crates.io. The Makefile checks the archive
digests in [sources.sha256](sources.sha256) before using rustc directly. Both
executables target x86-64-v3. The peer uses edition 2021, optimization level 3,
fat LTO and one code generation unit.

To check the oracle from the repository root with the shared kit, use a fresh
output directory and keep it at the same path for the run.

```bash
src=$PWD/tools/perf/portable/workloads/std-omap-cow-btree
out=$(mktemp -d)
"$HIRSEL" build tools/perf/portable/workloads/std-omap-cow-btree/hirsel \
  --release --frozen --package-store core/vendor --target-cpu x86-64-v3 \
  --grant Args --grant Stdout --grant Clock --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$src/Makefile" check
(cd "$out" && ./hirsel run bytes snapshot-cow && ./peer run bytes snapshot-cow .)
```

## Corpus and checks

One SplitMix64 stream starting at `0x4f4d4150` writes little-endian 64-bit words
in the following order. Both drivers load these files before timing.
[corpus.sha256](corpus.sha256) pins the input bytes.

| File | Words | Meaning |
|---|---:|---|
| edits.bin | 500,000 | Low 13 bits select the key. Two zero high bits mean remove. Otherwise bits 16–31 select a replacement value. |
| points.bin | 65,536 | Low 13 bits select a key, including misses. |
| ranges.bin | 4,096 | Low 13 bits select the inclusive lower key. Bits 16–21 plus one give the width to the exclusive upper key. |
| pool.bin | 65,536 | Value words for both shapes. |

The byte keys start with the big-endian key number to preserve numeric order.
Two SplitMix64 words derived from the number fill the suffix. Byte values begin
with a little-endian pool word followed by seven derived words.

The check writes one binary log per shape and mutation regime. It records
a presence byte and the complete previous value for each mutation. Hirsel
reads that value before removal because `remove_owned` returns the new map.
The peer uses the value returned by `remove`. Inserts use the previous value
reported by each API.

After each 1,024 edits and the final 288, the log records the live length and
ordered state digest, then the same fields for every retained snapshot before
eviction. Each historical digest must still equal its original value. The
check partitions the queries proportionally among those 489 checkpoints and
also replays all queries on the final state. It records every point outcome
and the exact count and ordered key/value digest of each scan. Digests use
FNV-1a over the full serialized bytes, with a length prefix for whole maps.
`make check` compares the two logs byte for byte and checks their SHA-256
against [answers.txt](answers.txt).

## Measurement

Each row starts in its own process. The FIFO handshake brackets the kernel for
perf. Both programs read a monotonic clock inside that window. Input generation,
pool construction, oracle checks, output hashing and final teardown are outside.

- **Unique owner** uses consuming `insert_owned` and `remove_owned` so unshared
  nodes can be edited through `arc.with_unique`. Inserts clone key and value
  from the immutable pools on both sides.
- **Snapshot COW** runs the same edits and retains a new root every 1,024 edits.
  Replacing the oldest slot drops that root inside the timer. The final eight
  roots and the live tree survive the timer.
- **Point lookup** starts from the final unique tree. It counts borrowed hits
  and adds each hit's first value word.
- **Range scan** starts from the same final state. Both drivers copy the bounds
  and materialize owned rows and end offsets into preallocated output buffers.
  Rust clones the iterator's borrowed pairs to match `std.omap.next`.

## Measurement on 29 December 2026

The shared kit was `6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1` and rustc was
`1.99.0 (b940084d7)`. Both release binaries built on bazelbox-03 ran unchanged
on bazelbox-04, an Intel Core i9-13900, with `taskset -c 0` and the powersave
governor. CPU 0 is in the performance set 0–15. Both Atom events reported
`<not counted>` throughout. Each cell lists Hirsel / imbl median totals over
five interleaved pairs after one warm-up pair. The ratio uses instructions.
Wall times varied with shared-host load, especially on the byte rows.

| Row | Instructions | Cycles | Kernel ms | Ratio |
|---|---:|---:|---:|---:|
| u64-unique-owner | 411,271,326 / 248,546,402 | 162,318,978 / 140,377,490 | 34.144 / 29.481 | 1.655 |
| u64-snapshot-cow | 605,477,431 / 360,264,158 | 262,960,763 / 228,323,088 | 56.278 / 48.472 | 1.681 |
| u64-point-lookup | 15,998,139 / 16,647,818 | 9,735,868 / 11,794,756 | 2.078 / 2.583 | 0.961 |
| u64-range-scan | 11,497,324 / 10,598,889 | 3,922,060 / 4,520,517 | 1.165 / 1.273 | 1.085 |
| bytes-unique-owner | 914,204,628 / 616,952,162 | 682,562,436 / 524,436,432 | 164.406 / 113.470 | 1.482 |
| bytes-snapshot-cow | 1,204,587,693 / 2,515,806,068 | 1,177,332,059 / 1,905,004,232 | 329.388 / 584.459 | 0.479 |
| bytes-point-lookup | 61,757,993 / 49,930,742 | 57,430,794 / 48,727,382 | 18.493 / 15.017 | 1.237 |
| bytes-range-scan | 50,061,221 / 54,590,143 | 23,316,837 / 20,226,054 | 14.124 / 11.185 | 0.917 |

## Compiler evidence

Separate FIFO-controlled instruction profiles on CPU 0 of bazelbox-05
sampled five replays of each mutation regime. In the byte unique-owner
loop, `upper_child` and `leaf_find` accounted for 1,170 of 2,334 mapped
samples. In byte snapshot churn those searches accounted for 1,198 of
3,526, `Arc[Entry]` release for 432 and `copy_run` for 299. The flat
unique-owner profile put 101 of 405 in `last_at_most` and 72 in
`edit_owned_branch`. The latter also maintains storage charges and node
stamps, so the overall tree gap cannot be attributed to code generation alone.

The release evidence build showed separate flat and byte specializations of
`get` and `next`. The two `next` bodies used 365 and 2,501 code bytes.
The unique-owner branch of `edit_owned_arc` tests the node count directly.
There was no isolated indirect callback cost to report. A separate sampled
`hirsel prof exec --mem=sampled --no-cpu` capture attributed retained bytes
to the input pool, replay, cell allocation and leaf packing.

The reductions below used seven pairs per size on bazelbox-04 CPU 0 with
GCC 15.2.0 at `-O3 -ffp-contract=off` and the same Hirsel kit. Ratios divide
the difference of the outer medians by the corresponding C difference.
Linearity is the smaller adjacent median delta divided by the larger.

| Reduction | Sizes | Instructions | Cycles | Instruction linearity H / C | Cycle linearity H / C |
|---|---|---:|---:|---:|---:|
| [Byte ordering](../../../mine/veins/x64-byte-order-spills/) · x86-64-v3 | 100003, 2100003, 4100003 | 1.394368× | 0.337740× | 0.9999995 / 0.9999999 | 0.998954 / 0.999777 |
| [Reference sharing](../../../mine/veins/x64-rc-share-cas-loop/) · baseline x86-64 | 10003, 10010003, 20010003 | 2.548387× | 1.195910× | 0.9999997 / 0.9999996 | 0.999214 / 0.999078 |

The byte reduction exposes extra instructions. Hirsel spills lengths and
order tags before its first vector comparison. GCC passes the shorter length
to `memcmp`. Hirsel still wins on cycles in this reduction. Reversing the
C operands changed the first answer from 3484466716651104221 to
9233423527330653185. On the shared path, `copy_run` uses a retrying
`lock cmpxchg` and the generated release helper uses `lock sub`. The existing
reference-sharing reduction covers that pattern and keeps its original baseline.
