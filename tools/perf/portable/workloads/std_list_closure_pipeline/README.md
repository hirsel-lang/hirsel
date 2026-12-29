# `std_list_closure_pipeline`

Benchmarks pure-Hirsel `core/std/list.hirsel` higher-order `scoped fn` closure pipelines (`filter_map`, `map`, `sort`, `dedup_by`, `is_sorted_by`, `binary_search_by`, `partition_point`, `position`, `find`, `any`, `all`) against pinned `rust-itertools/itertools` `0.16.1` (`ec8cc6696eaf22977547f38942f46098715de6ff`, with `either 1.15.0`) + `core::iter` / `core::slice` on `x86-64-v3`.

> Note: `compiler-kit/hirsel` (`243a7f4e4a1d802670a5996f8b933bb875595ead`) ships 10 of the 11 `core/std/list.hirsel` functions directly under `list.*`; `filter_map` is mirrored via the exact 8-line generic `core/std/list.hirsel` body in `hirsel/main.hirsel` until the bundled compiler kit advances past `2309d08e93c`.

## Pinned Peer Sources (`sources.sha256`)

- `itertools.tar.gz` (`rust-itertools/itertools` `v0.16.1`, commit `ec8cc6696eaf22977547f38942f46098715de6ff`):
  `a13cdcbb45a381a20a8f216bf84db267572310e496bf816fa3a5bb0f6f210ab2`
- `either.crate` (`either 1.15.0`):
  `48c757948c5ede0e46177b7add2e67155f70e33c07fea8284df6576da70b3719`

Both rlibs (`libeither.rlib`, `libitertools.rlib`) are built with `rustc --edition 2018 -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3 -C embed-bitcode=yes`, and `peer` links with `-C lto=fat`.

## Corpus (`corpus.sha256`, 47.1 MiB, SplitMix64 seed `0x4c495354`)

| File | Contents | SHA-256 |
|---|---|---|
| `records.bin` | 262,144 composite `(key: u64, bucket: u32, weight: i32, flags: u32)` records | `b649a7ebb40467d462a10ab803e5dd41d13c730da31440bb93ba9c69e67f0d27` |
| `queries.bin` | 131,072 sorted lookup queries over the compacted table | `2e3965bc00aeb2a0723ce816d7dd4eefca933f85f2f814427e3f550aeec96f24` |
| `skew.bin` | 4 × 524,288 adversarial skew batches (all-equal, reverse-sorted, pipe-organ, 95%-filtered sparse) | `d2eaeed22f715a9f9cb4d0e6a7e32055d68719b8d5df797724f9119cd8e39132` |
| `boundary.bin` | 256 boundary/degenerate inputs (empty, singleton, out-of-range misses, all-filtered, unsorted `is_sorted_by`) | `3ee35ef8ff58e0e1746ea09f0f71881cc848e9718738b86c7b375ff6afb5f131` |

## Oracle Parity (`answers.sha256`)

Both binaries pass exact byte-for-byte `cmp` on all four outputs:

| Output | SHA-256 |
|---|---|
| `peer.pipeline` / `hirsel.pipeline` | `ab91e75c888c0a3c6d26151f23e567ef8b9e20b795b77ca7355501f3f8d28c25` |
| `peer.queries` / `hirsel.queries` | `5f4d6942a8dac85ba854da1a0f9f43889fded31974071dc161ca86d2c787b644` |
| `peer.skew` / `hirsel.skew` | `8b1f31448c317d68015493b155832efedb52a5c3ea838089f6e72be3ffdaee6f` |
| `peer.boundary` / `hirsel.boundary` | `f42b6b8c8f1b8d76f0a9c09ddc75c6cb50e4612608ac68e4987c260b4a20d417` |

## Paired P-Core ABAB Measurements (`measurements.tsv`)

6 alternating AB/BA pairs per row on one pinned `x86-64-v3` performance core (`perf stat -D -1 --control=fifo`, `core_running_pct=100.00`, `cpu_atom=<not counted>` on all 48 records):

| Row | Units | Hirsel insns | itertools insns | Insn ratio | Hirsel cycles | itertools cycles | Cycle ratio | Hirsel br-miss | itertools br-miss | Hirsel wall | itertools wall |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `projection` | 4,194,304 | 168,797,121 | 75,083,087 | 2.25× | 130,795,634 | 91,942,087 | 1.42× | 2,253,036 | 2,279,190 | 29.47 ms | 20.50 ms |
| `compact` | 512,924 | 882,994,624 | 402,818,379 | 2.19× | 458,662,643 | 190,373,563 | 2.41× | 4,165,957 | 1,078,342 | 97.57 ms | 42.70 ms |
| `skew` | 2,097,152 | 4,482,644,948 | 949,531,271 | 4.72× | 1,187,265,589 | 319,090,328 | 3.72× | 7,833,266 | 1,787,688 | 251.80 ms | 78.58 ms |
| `queries` | 262,144 | 448,133,867 | 435,098,502 | 1.03× | 259,647,292 | 279,572,727 | 0.93× | 5,005,198 | 670,040 | 53.99 ms | 57.37 ms |

## Filed Compiler Veins

- `scoped-capture-loop-reload` (`2.33×` insns, `1.84×` cycles vs GCC): inlined `scoped fn` beside `list.push` reloads immutable scalar capture pointers from the closure env and double-dereferences them on every iteration.
- `x64-list-sort-scoped-less-call` (`3.11×` insns, `2.11×` cycles vs GCC): `std.list.sort` calls an outlined `less(xs, i, j, before)` helper per comparison with stack-frame setup, repeated bounds checks on `i`/`j`, double-deref of captured scalars, and a redundant branch.
