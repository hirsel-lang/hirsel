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

A is the baseline from `69344da81b6`. B is the candidate. Both sides used
the shared self-host kit `6ceb70bdeb91` with resident workspace checkers disabled,
`--release` and `--libraries core`.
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

### Final comparison on primary P-core runner

B contains the source changes in `b6af886797a`. All 96 runs used logical
CPU 5 on an i9-13900. Each run recorded all four P-core counters for the
full interval and no Atom counts. All 15 cases matched the expected results
across builds and peers.

The sparse-hi-miner input executed 84% fewer instructions after the change.
Both passes improved, but the individual measurements varied substantially.
A took 1,298 and 558 ms. B took 195 and 120 ms. The two EnTT runs took
752 and 699 ms. The primary evidence is the reduction in work at the same
checksum. The mean wall times describe these runs only.

| Case | Build | Wall ms | M instructions | M cycles | Cache misses | Branch misses |
|---|---|---:|---:|---:|---:|---:|
| Gaps | A | 38.98 | 480.14 | 134.59 | 47492 | 212302 |
| Gaps | B | 19.24 | 150 | 55.99 | 25692 | 224646 |
| Gaps | C++ | 23.17 | 318.57 | 68.91 | 42098 | 218280 |
| Dense | A | 77.94 | 726.99 | 271.24 | 40210 | 531309 |
| Dense | B | 72.88 | 681.12 | 266.47 | 31479 | 530971 |
| Dense | C++ | 14.47 | 192.78 | 47.61 | 26582 | 13095 |
| Pool | A | 138.49 | 1611.71 | 472.57 | 14167670 | 781561 |
| Pool | B | 92.89 | 1224.23 | 309.52 | 9246168 | 768731 |
| Pool | SlotMap | 53.9 | 244.22 | 160.51 | 4616837 | 6568 |
| Walk | A | 50.98 | 219.86 | 158.07 | 4150084 | 8067 |
| Walk | B | 52.32 | 216.11 | 159.28 | 4274606 | 8291 |
| Walk | SlotMap | 42.28 | 90.87 | 129.35 | 3115354 | 7010 |
| Churn | A | 117.73 | 1360.43 | 426.85 | 384383 | 989183 |
| Churn | B | 110.15 | 946.85 | 403.9 | 296472 | 893674 |
| Churn | IndexMap | 133.91 | 736.21 | 500.35 | 457847 | 137913 |
| Bulk | A | 280.22 | 2901.11 | 1019.04 | 63603 | 146920 |
| Bulk | B | 13.11 | 123.15 | 36.31 | 10218 | 13080 |
| Bulk | RoaringBitmap | 6.89 | 45.08 | 15.32 | 8511 | 9660 |
| Bulk | C++ | 3.63 | 11.1 | 5.52 | 15678 | 13426 |
| Sweep | A | 107 | 916.41 | 342.35 | 1051500 | 474169 |
| Sweep | B | 85.15 | 648.08 | 281.42 | 626815 | 232859 |
| Sweep | BTreeMap | 82.31 | 500.06 | 271.14 | 314189 | 1480364 |
| sparse-hi-miner | A | 927.83 | 11903.69 | 3153.89 | 1487107 | 759372 |
| sparse-hi-miner | B | 157.85 | 1901.03 | 550.32 | 723039 | 101135 |
| sparse-hi-miner | EnTT + C++ | 725.29 | 9390.48 | 2541.48 | 1239971 | 5566180 |

### Control workloads on the same core

Instruction counts agreed to the precision shown for every A/B pair below.
These controls do not establish a speed change. For example, the identical
ordered-index executables differed by 103 ms in mean wall time.

| Case | Build | Wall ms | M instructions | M cycles | Cache misses | Branch misses |
|---|---|---:|---:|---:|---:|---:|
| sparse | A | 5.28 | 41.56 | 13.32 | 4456 | 12501 |
| sparse | B | 5.27 | 41.56 | 13.34 | 6288 | 10906 |
| sparse | C++ | 5.21 | 30.45 | 12.34 | 18039 | 19642 |
| roaring | A | 12.2 | 92.7 | 36.02 | 8832 | 30380 |
| roaring | B | 11.97 | 92.7 | 36.12 | 8892 | 30009 |
| roaring | CRoaring | 7.31 | 56.59 | 21 | 7185 | 5889 |
| data-structures | A | 24.25 | 77.53 | 72.41 | 120673 | 234239 |
| data-structures | B | 25.09 | 77.53 | 74.74 | 122904 | 235033 |
| data-structures | Rust | 26.54 | 58.56 | 72.5 | 157923 | 180743 |
| data-structures | C | 16.12 | 56.61 | 44.78 | 67203 | 177079 |
| orderbook | A | 404.69 | 3168.6 | 1429.14 | 424116 | 25783295 |
| orderbook | B | 400.02 | 3168.6 | 1426.52 | 393906 | 25777266 |
| orderbook | C++ | 414.59 | 1463.13 | 1475.63 | 479079 | 27144085 |
| spatial-rtree | A | 147.68 | 1432.83 | 532.49 | 44015 | 2925164 |
| spatial-rtree | B | 149.84 | 1432.83 | 535.69 | 55292 | 2931368 |
| spatial-rtree | nanoflann | 150.72 | 990.42 | 525.93 | 89075 | 8195050 |
| clickbench | A | 72.99 | 745.75 | 209.05 | 538426 | 335084 |
| clickbench | B | 71.67 | 745.75 | 207.57 | 644087 | 329412 |
| clickbench | DuckDB | 89.51 | 508.24 | 234.76 | 1371474 | 766144 |
| join-index | A | 1527.85 | 3236.09 | 5183.23 | 97092456 | 3022733 |
| join-index | B | 1630.57 | 3236.09 | 5154.54 | 99861648 | 3071997 |
| join-index | BTreeMap | 1075.49 | 1480.96 | 3250.92 | 59938029 | 18547432 |
| join-index | C | 1071.28 | 1499.79 | 3430.35 | 64214636 | 26890134 |

### Initial comparison on secondary P-core runner

On the secondary x86-64 runner the dense and gaps rows used P-core 10 after separating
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
table matched its SHA-256.

## Findings and rejected changes

- The first SIMD gap loop enlarged the dense cursor path. Dense scans rose
  from 727 million to 1,292 million instructions. Moving block skipping
  into a helper kept the first-word return small.
- A five-probe flat-key OMap search over 16–32 entries cut instructions
  from 3,236 million to 3,135 million on ordered-index-l3. Elapsed time
  and cycles rose in both trials, so the existing search stays.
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

### Rejected variants on secondary P-core runner

These trials used the same A, variant, A, variant order followed by two
runs per peer. The five-probe search saved about 3% of instructions, but
mean cycles increased on both cores. Wall times varied widely. On core 8,
the two baseline ordered-index runs took 1.37 and 3.82 seconds. The
final ordered-index executable matches A byte for byte.

| Case | P-core | Build | Wall ms | M instructions | M cycles | Cache misses | Branch misses |
|---|---:|---|---:|---:|---:|---:|---:|
| Dense | 8 | A | 63.58 | 727 | 287.95 | 13982 | 515814 |
| Dense | 8 | Inline SIMD | 93.68 | 1291.86 | 423.61 | 18800 | 534268 |
| Dense | 8 | C++ | 17.25 | 192.78 | 71.44 | 10814 | 13321 |
| join-index | 8 | A | 2590.79 | 3236.09 | 5865.92 | 104503598 | 3493774 |
| join-index | 8 | Five probes | 2776.61 | 3135.37 | 6235.4 | 99940041 | 2932506 |
| join-index | 8 | Rust BTreeMap | 2811.6 | 1480.96 | 4370.92 | 73208110 | 19751029 |
| join-index | 8 | C B+Tree | 2557.21 | 1499.72 | 4061.17 | 70189443 | 28132993 |
| join-index | 10 | A | 1272.66 | 3236.09 | 5617.18 | 83212236 | 3095258 |
| join-index | 10 | Five probes | 1920.88 | 3135.36 | 6081.33 | 84124887 | 2650261 |
| join-index | 10 | Rust BTreeMap | 1148.13 | 1480.96 | 4201.99 | 54253500 | 18735882 |
| join-index | 10 | C B+Tree | 2435.92 | 1499.72 | 4530.23 | 70611743 | 27584513 |
