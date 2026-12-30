# Read-only SQLite queries

This workload runs [the pure Hirsel engine](https://github.com/hirsel-lang/sqlite/tree/fb37297d97e4cbcbdbc307fc92f1cf90edd4f51b/engine)
against [SQLite 3.54.1](https://github.com/sqlite/sqlite/tree/57520227c95396ce39ba6ecaac8d475b78dd3964).
The driver imports only `hirsel.ai/sqlite_engine@0` and `std@1`. The Makefile checks the
release amalgamation by SHA-256. Its source ID matches the Git revision's
[manifest.uuid](https://github.com/sqlite/sqlite/blob/57520227c95396ce39ba6ecaac8d475b78dd3964/manifest.uuid).
Both builds target x86-64-v3. The C flags are `-O3 -DNDEBUG -march=x86-64-v3
-DSQLITE_THREADSAFE=0 -DSQLITE_OMIT_LOAD_EXTENSION`.

## Reproduce

From the repository root on Linux with GNU Make, curl, CMake, a C compiler and
OpenSSL development headers, build into a separate directory.

```sh
w="$PWD/tools/perf/portable/workloads/sqlite-engine-read"
d=$(mktemp -d)
hirsel build "$w/hirsel" --release --target-cpu x86-64-v3 --frozen \
  --package-store core/vendor --grant Args --grant Stdout --grant Clock \
  --dir "$d" -o "$d/hirsel"
make -C "$d" -f "$w/Makefile" check
"$d/hirsel" prepare range 256
"$d/peer" prepare "$d" range 256 "$d"
```

In a portable bundle, run `bash hirsel-perf/run --prepare --rows sqlite-engine-read`
then `bash hirsel-perf/run --measure --rows sqlite-engine-read` on a P-core.

## Frozen database and answers

[fixture.c](fixture.c) consumes SplitMix64 from seed `0x53514c33` in primary key
order for 10,000 accounts, 30,000 items and 60,000 orders. It creates two
secondary indexes and a compound view. [corpus.sha256](corpus.sha256) fixes
the resulting 4,137 pages of 4,096 bytes and [schedule.tsv](schedule.tsv).
Each positive line gives the name, SQL, optional second text parameter
(`-` omits it) and the ordered values for parameter 1. Negative lines contain
only a name and malformed SQL.

| Class | Query | Calls per batch | Rows per batch |
|---|---|---:|---:|
| point | Integer primary key, including a miss | 16 | 15 |
| range | Status and total range on the composite index | 8 | 508 |
| join | Orders joined to accounts and left joined to optional items | 4 | 256 |
| group | Counts, sums and minima with GROUP BY and HAVING | 4 | 30 |
| sort | Top 12 by total with ID as the tie breaker | 4 | 48 |
| view | Ordered range from a UNION ALL view of items and accounts | 4 | 256 |

`make check` compares the C and Hirsel output byte for byte with [answers.txt](answers.txt).
Each driver checks both preparation strategies and requires all three syntax errors
at prepare time. Each SHA-256 covers one ordered batch. Each statement starts
with byte `ff` and a little-endian u32 column count, even for an empty result.
Rows start with byte `00`. Column tags 1 through 5 mean integer, real, text,
blob and null. The first two carry little-endian i64 or binary64 bits. Text
and blobs carry a little-endian u64 byte count and the original bytes. Null
has no payload.

## Timing

Each process preloads the immutable database into the OS page cache, opens a
16 MiB pager and warms it with one batch. SQLite uses `SQLITE_OPEN_READONLY`,
4,096 cache pages, no mmap and one read transaction matching the Hirsel reader's
single snapshot. This keeps file locks and change-counter reads out of the
per-statement comparison.

* `prepare` prepares, binds, steps, extracts the typed rows and destroys a new
  statement for each key. The last batch supplies the digest.
* `reuse` rebinds the prepared statement, steps to completion and resets it
  for each key. It counts every timed row and replays one batch with column
  extraction after timing to check its digest.

Both paths bracket the kernel with the portable runner's perf control FIFOs
and monotonic clock. Database generation, startup, preloading, warmup,
SHA-256 and reporting are outside the window. Every sample checks the call
count, total rows and digest against the frozen values.

## P-core measurements

Measured on 30 December 2026 on CPU 10 of an Intel Core i9-13900
(`cpu_core` 0–15), engine revision `fb37297d97e4`, shared kit
`3d4cddd588dd`, x86-64-v3 release build. H is Hirsel and C is SQLite 3.54.1.
Each value is the median of nine interleaved pairs for the stated number of
calls (zero dropped samples; A/A noise on `prepare-point`: 1.008×). Instructions
and cycles are user-mode totals (`cpu_atom` reported `<not counted>`). The ratio
divides H cycles by C cycles. All 216 samples matched the oracle.

| Row | Calls | H insns | H cycles | H ms | C insns | C cycles | C ms | H/C |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| prepare-point | 16384 | 382008368 | 203529923 | 127.251 | 379522417 | 210837916 | 132.161 | 0.97× |
| reuse-point | 262144 | 617220825 | 262275588 | 112.231 | 777930886 | 398439812 | 188.368 | 0.66× |
| prepare-range | 2048 | 555684602 | 275763461 | 148.451 | 468259581 | 302090728 | 130.195 | 0.91× |
| reuse-range | 2048 | 384907020 | 164714558 | 63.499 | 307022906 | 204749131 | 75.323 | 0.80× |
| prepare-join | 1024 | 415389708 | 181443526 | 69.993 | 327947429 | 207134258 | 72.573 | 0.88× |
| reuse-join | 1024 | 274483792 | 111494470 | 43.366 | 204825373 | 127672179 | 60.965 | 0.87× |
| prepare-group | 512 | 522979227 | 194755866 | 63.503 | 668903080 | 290193328 | 87.565 | 0.67× |
| reuse-group | 512 | 478570226 | 152665584 | 90.928 | 640625480 | 247881270 | 148.248 | 0.62× |
| prepare-sort | 1024 | 300112836 | 123134041 | 63.931 | 338046631 | 150929626 | 89.036 | 0.82× |
| reuse-sort | 1024 | 239504723 | 90278265 | 53.145 | 295601786 | 140295287 | 67.931 | 0.64× |
| prepare-view | 2048 | 575828010 | 233135432 | 93.796 | 547614094 | 254631155 | 96.452 | 0.92× |
| reuse-view | 2048 | 297879116 | 98061196 | 36.263 | 309750584 | 134008893 | 53.521 | 0.73× |

### AMD measurements

Measured on 30 December 2026 on CPU 2 of an AMD EPYC 7401P 24-Core Processor,
same engine revision `fb37297d97e4` and shared kit `3d4cddd588dd`, median of
nine interleaved pairs (zero dropped samples; A/A noise on `prepare-point`:
0.940× on a shared host). All 216 samples matched the oracle.

| Row | Calls | H insns | H cycles | H ms | C insns | C cycles | C ms | H/C |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| prepare-point | 16384 | 382166205 | 274958434 | 234.277 | 378742054 | 306946662 | 261.481 | 0.90× |
| reuse-point | 262144 | 615679841 | 248372306 | 210.961 | 777439556 | 400661959 | 339.462 | 0.62× |
| prepare-range | 2048 | 555573513 | 330771583 | 330.403 | 465168619 | 400615644 | 392.335 | 0.83× |
| reuse-range | 2048 | 383987584 | 249810195 | 241.767 | 307022939 | 290868261 | 289.574 | 0.86× |
| prepare-join | 1024 | 415682786 | 214890176 | 182.172 | 325828745 | 230541025 | 195.247 | 0.93× |
| reuse-join | 1024 | 274091915 | 124532843 | 105.433 | 204825438 | 138932334 | 117.453 | 0.90× |
| prepare-group | 512 | 523298726 | 364466157 | 351.791 | 668988997 | 533787015 | 495.738 | 0.68× |
| reuse-group | 512 | 478810938 | 298128701 | 258.679 | 640818450 | 388202048 | 349.025 | 0.77× |
| prepare-sort | 1024 | 300110893 | 136133790 | 118.702 | 338245393 | 227538365 | 193.366 | 0.60× |
| reuse-sort | 1024 | 239525334 | 97125370 | 82.285 | 296065173 | 149312265 | 126.822 | 0.65× |
| prepare-view | 2048 | 575786888 | 456522733 | 388.640 | 544053612 | 482224221 | 413.689 | 0.95× |
| reuse-view | 2048 | 297239681 | 157677978 | 152.599 | 309749438 | 231387050 | 227.539 | 0.68× |

### Branches and data loads

Miss rates divide median misses by median retired branches in each category.
The last column per engine counts retired loads missing L3, measured with
`mem_load_retired.l3_miss`. Indirect rates use `br_inst_retired.indirect`
and `br_misp_retired.indirect`. A separate plan inspection confirmed that
the range scan opened the secondary index at root 3748 and the table at root 4.

| Row | H branch | H indirect | H L3 | C branch | C indirect | C L3 |
|---|---:|---:|---:|---:|---:|---:|
| prepare-point | 0.025% | 2.070% | 163 | 0.046% | 0.007% | 121 |
| reuse-point | 0.153% | 0.004% | 55 | 0.235% | 0.005% | 148 |
| prepare-range | 0.140% | 0.531% | 927 | 0.835% | 1.664% | 1598 |
| reuse-range | 0.227% | 0.029% | 1050 | 1.164% | 1.942% | 1865 |
| prepare-join | 0.190% | 0.435% | 1013 | 0.816% | 0.806% | 1148 |
| reuse-join | 0.256% | 0.026% | 669 | 1.098% | 0.867% | 1082 |
| prepare-group | 0.233% | 0.084% | 1199 | 0.809% | 2.050% | 875 |
| reuse-group | 0.260% | 0.005% | 1351 | 0.834% | 2.061% | 909 |
| prepare-sort | 0.136% | 0.288% | 586 | 0.363% | 2.559% | 630 |
| reuse-sort | 0.161% | 0.090% | 546 | 0.405% | 2.679% | 530 |
| prepare-view | 0.058% | 0.364% | 349 | 0.058% | 0.035% | 329 |
| reuse-view | 0.049% | 0.193% | 265 | 0.066% | 0.024% | 228 |

### Compiler reproductions

The release and evidence builds had the same image SHA-256,
`51e1f403ddf97ebba284ee95f1aebdae0c36b823d4fb97f694b1473cb4107e6e`.
A separate `hirsel prof exec` capture on the same CPU model at 199 Hz
for `reuse view 131072` recorded 5,315 samples, zero lost or unresolved.
The interpreter `vdbe.run` took 49.44% of sampled self cycles. Its
`--emit-evidence` row reported 397 IR branches and 33,126 code bytes.
Disassembly showed a jump table for tags 0–85. The profile attributed
435 samples to the match at line 1371 and 444 to the operand pair at
line 1435. Both engines already use indirect dispatch. The measured
reductions isolate smaller costs inside a query.

* [Cold call arguments](../../../mine/veins/cold-call-packs-records/main.hirsel)
  reproduces the pair of register reads before the VDBE integer fast path.
  Hirsel stores six words before the tag tests. GCC saves one packed record.
* [High continuation bits](../../../mine/veins/x64-high-bit-branch/main.hirsel)
  isolates the tests in `record.short` (2.56% of sampled self cycles).
  Hirsel uses separate branches for bits 55, 47 and 39. GCC combines
  the final choices with a conditional move. This costs cycles despite
  similar instruction counts.

Each reduction used seven alternating-order pairs at 10,003, 16,010,003
and 32,010,003 iterations, with identical stdout at each size. The shorter
4-million-step pilot had noisy cycle slopes and failed linearity. The table
uses the 16-million-step runs. Ratios divide the end-to-end difference of
the medians. Linearity is the smaller adjacent difference divided by the
larger, shown for H and C. These are isolated loop ratios, not shares of
the end-to-end gap.

| Reduction | Insn ratio | Cycle ratio | Insn linearity H / C | Cycle linearity H / C |
|---|---:|---:|---:|---:|
| Cold call arguments | 1.371047 | 1.595451 | 1.000000 / 1.000000 | 0.871691 / 0.879590 |
| High continuation bits | 0.990383 | 1.437075 | 0.999985 / 0.999987 | 0.850161 / 0.980554 |
