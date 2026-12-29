# Layout-aware access tests

These are the test inputs and expected results for standard library experiment 5.
The release measurements include construction, process startup and output.
Times are per process. The counters cover user-mode execution.

## Oracles

- **Gaps and dense.** In a 16,777,216-bit set, set every 16,381st or third
  position starting at zero. Sum the positions returned by `next_set` over
  200 or three traversals respectively. Expect 1,719,349,760,000 and
  140,737,496,743,935. The C++ peer clears the lowest set bit in each word
  after counting its trailing zeros. [BitSet](bitset.hirsel) checks the first
  word mask, every starting alignment and the partial last block.
- **Bulk.** For indices 0 through 262,143, put nonmultiples of three in A
  and nonmultiples of five in B. Repeat union, intersection and difference
  ten times on A against B without resetting A. Sum A's length after each
  operation. Expect 4,229,252. [HiBitSet](hi_bitset.hirsel) also checks
  exact membership against independent predicates across summary boundaries,
  unequal extents and reuse after emptying a subtree.
- **Churn.** Reserve 65,536 entries. For each of 24 rounds insert value
  `i` at key `(i * 7919) % 65536` for every index, then remove in key order.
  Removed values sum to 51,538,821,120. [SparseSet](sparse_set.hirsel)
  checks moved indices, replacement and reuse at both ends of the key space.
- **Pool and walk.** Insert 131,072 records of 128 bytes, with the index in
  the first word. Remove all except multiples of 16. In 96 passes over the
  original handles, `contains` must succeed 786,432 times. In 96 slot-order
  walks the first words must sum to 51,533,316,096. [Pool](pool.hirsel)
  checks growth after slot reuse with owned strings. The
  [internal laws](pool_internal.hirsel) seed the last usable generation.
- **Sweep.** Build a sorted map holding `i -> i` for 0 through 65,535.
  Starting from that version each time, remove the keys equal to 3 modulo
  8 with `remove_sorted`. Add the remaining size and both fields at rank
  3,456 over 64 repetitions. Expect 4,175,616. The Rust BTreeMap peer
  clones and deletes to retain the input. [OMap](omap.hirsel) also checks
  every survivor, the original version, node occupancy and storage charges.

## Release comparison

The baseline is `69344da81b6`. Both sides used the shared self-host kit
`6ceb70bdeb91` with `HIRSEL_NO_RESIDENT=1`, `--release` and `--libraries core`.
The build command requires the library root to match the kit's capture.
The scratch packages therefore used the matching core root and listed the
six source files as local `std.*` modules on **both** sides. The workload
sources were unchanged. A CPU profile resolved the local hierarchical lookup
and ordered search functions. The original sparse-hi-miner profile attributed
87% of sampled cycles to `next_nonzero_word` and `next_set` together.

Run the seven cases above with the same input for A, B, A, B, then each
reference twice. For the portable workloads below, use the named row's
arguments without the optional counter FIFO. Compare the row's `checks.same`
and `checks.expect` fields across all runs. The reference builds use Rust
`-O` and C++ `-O3` for the focused cases, and the portable build flags for
the workloads. The Rust crates are slotmap 1.1.1, indexmap 2.13.0 and
roaring 0.11.5. The C++ bulk reference uses flat words and popcounts.
The peers have different storage and ownership contracts.

Each row below gives the arithmetic mean of two observations. M denotes
millions. The wall time comes from `duration_time`. The four hardware
events are `instructions:u,cycles:u,cache-misses:u,branch-misses:u`.
Pin perf to the CPU list in `/sys/devices/cpu_core/cpus`, then pin the
command to one P-core with `taskset -c`. Every `cpu_atom` event must
read `<not counted>`. Shared-machine scheduling affects wall times and
cache counts. These pairs do not establish small differences in speed.

On bazelbox-03 the dense and gaps rows used P-core 10 after separating
the gap helper. The other cases used P-core 8. The first pairs for the
other modules preceded that change and the removal of the experimental
OMap lookup. The focused routines measured by those pairs stayed the same.

| Case | Build | Wall ms | M instructions | M cycles | Cache misses | Branch misses |
|---|---|---:|---:|---:|---:|---:|
| Pool | A | 123.62 | 1611.72 | 518.2 | 2669984 | 89593 |
| Pool | B | 92.93 | 1224.23 | 363.38 | 4365180 | 140910 |
| Pool | SlotMap | 39.15 | 244.22 | 141.7 | 1386732 | 6840 |
| Walk | A | 36.93 | 219.86 | 133.74 | 994016 | 9090 |
| Walk | B | 38.36 | 216.11 | 144.37 | 1353260 | 9727 |
| Walk | SlotMap | 29.77 | 90.87 | 103.67 | 903418 | 10113 |
| Churn | A | 101.87 | 1360.43 | 457.51 | 32837 | 986067 |
| Churn | B | 79.82 | 946.85 | 335.69 | 23105 | 898932 |
| Churn | IndexMap | 75.18 | 736.2 | 320.77 | 13365 | 135658 |
| Bulk | A | 180.89 | 2901.11 | 792.12 | 7611 | 154768 |
| Bulk | B | 9.62 | 123.15 | 39.12 | 3557 | 13058 |
| Bulk | RoaringBitmap | 4.58 | 45.08 | 16.27 | 1546 | 9647 |
| Bulk | C++ | 1.93 | 11.1 | 4.3 | 5987 | 13182 |
| Sweep | A | 75 | 916.42 | 318.66 | 22431 | 449816 |
| Sweep | B | 60.43 | 648.08 | 257.61 | 22832 | 227099 |
| Sweep | BTreeMap | 54.69 | 500.06 | 229.45 | 21840 | 1369338 |
| sparse-hi-miner | A | 855.33 | 11903.73 | 3583.97 | 530450 | 763683 |
| sparse-hi-miner | B | 161.65 | 1901.05 | 636.5 | 558002 | 119833 |
| sparse-hi-miner | EnTT + C++ | 1095.3 | 9390.48 | 4269.27 | 805095 | 5666824 |
| Dense | A | 68.11 | 727 | 293.55 | 37213 | 437351 |
| Dense | B | 61.26 | 681.13 | 275.01 | 33912 | 222613 |
| Dense | C++ | 17.63 | 192.78 | 70.75 | 31564 | 13637 |
| Gaps | A | 69.23 | 480.14 | 170.09 | 108246 | 213264 |
| Gaps | B | 31.95 | 150 | 72.8 | 41714 | 219739 |
| Gaps | C++ | 25.45 | 318.57 | 100.46 | 52945 | 218450 |

## Workload checks

| Portable workload | Row | Expected result |
|---|---|---|
| sparse-hi-miner | churn-and-intersection | 49,604 dense entries, 3,075,615 visits, checksum 4,512,887,527,243 |
| sparse | small-uniform-spmv | 3,138,560 units, digest `c0397b0b903c3ded` |
| roaring | census-income-or | 30,000 nonempty pairs |
| data-structures | btree-insert_random | 150,000 operations, verification `16567001568773964762` |
| join-index | ordered-index-l3 | 2,244,608 operations, 917,504 live keys, digest `804ab4adee971509` |
| orderbook | stream | 20,000,000 events, 3,306,148 trades, volume 143,499,357 |
| spatial-rtree | plane-16k-nearest-1 | 819,200 queries, sum 33,400,065 |
| clickbench | q6 | 7 queries, answer 20,012 |

The dedicated sparse-hi-miner workload exercises sparse-set churn and
three-way hierarchical intersection. The ordered index uses OMap, but its
delete operation is `remove_owned`. It never calls `remove_sorted`. The
other six workloads do not directly call these five modules. Their sparse
matrix, compressed bitmap, B-tree, matching, spatial and Parquet code is
distinct. The sparse and roaring compiler cases under
`tools/perf/mine/veins` concern sentinel and reduction code, loop-invariant
dispatch and merge tails. The final A and B executables were byte-identical
for six control rows. Roaring had identical `.text` sections.

All eight final workload outputs agreed with their peers. DuckDB and the
candidate also matched the full ClickBench answer file, and the generated
table matched its SHA-256. The seven control cases have output checks
only here. The attempted timing runs found no free P-core.

## Findings and rejected changes

- The first SIMD gap loop enlarged the dense cursor path. Dense scans rose
  from 727 million to 1,292 million instructions. Moving block skipping
  into a helper kept the first-word return small.
- A five-probe flat-key OMap search over 16–32 entries cut instructions
  from 3,236 million to 3,135 million on ordered-index-l3. Elapsed time
  and cycles did not improve consistently, so the existing search stays.
  An ordered persistent map requires ordered separators and versioned
  roots. A hash index would add storage and maintenance to this path.
- The generation column lets stale handles fail early. Slot-order walking
  still tests the occupied tag in the payload column. No general improvement
  in walking or cache misses is assumed.
- The generic OMap shift could not call `list.copy_within` inside
  `if plain[T]`. The checker reports `LANG-12` on a `T: shareable`
  parameter because the condition does not refine the static bound to
  `plain`. This is a question for the generic checker. The experiment
  established no missing popcount or trailing-zero instruction.
