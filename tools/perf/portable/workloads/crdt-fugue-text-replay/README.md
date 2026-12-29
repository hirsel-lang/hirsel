# Fugue text CRDT editing, convergence and snapshots

Run `bash hirsel-perf/run --rows crdt-fugue-text-replay` on Linux x86-64-v3.
Append `/sequential`, `/remote-apply`, `/materialize`, `/snapshot-save` or
`/snapshot-load` to select a row. Setup builds both drivers and verifies the
**entire** corpus before any timed row runs.

[crdt.hirsel](hirsel/crdt.hirsel) and [collab.hirsel](hirsel/collab.hirsel)
are exact copies from `hirsel-lang/crdt` at
`c0ddb8746b9d4922962934f6b7a7be3e6e1cf6f4` (`packages/crdt/{crdt,collab}.hirsel`).
Their SHA-256 digests are
`7bb0064d3ba0196ee3c8aa6ff844305d086d146e359f29f4ef32b8caf17d7fe2` and
`4660ae5475dbb563ae6cc76f514ef08542d30e7821a11c73ee7013609c85d9bb`.

[The Rust driver](peer.rs) builds [y-crdt 0.28.2](https://github.com/y-crdt/y-crdt/tree/1c77e8b456828535ed7e71284cd43a14c5d9c237)
(`yrs`) with its `Doc::transact_mut`, `Text::insert`, `Text::remove_range`,
`Text::get_string`, `TransactionMut::apply_update` and `Update::decode_v1`
entries. The [Makefile](Makefile) verifies all 34 [archive digests](sources.sha256),
compiles the dependency graph directly with `rustc` (zero Cargo invocations),
and links `peer` with
`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
Setup needs GNU Make, rustc, curl, tar, sha256sum and cmp.

## Inputs and exact oracle

[corpus.rs](corpus.rs) uses SplitMix64 seed `0x43524454` to freeze a single
5,359,946-byte binary trace (`trace.bin`) covering three workloads:

| Section | Operations / Cases | Final UTF-8 bytes | Final UTF-16 units |
|---|---:|---:|---:|
| Sequential typing + backspace trace | 259,000 | 97,913 | 74,539 |
| 4-author concurrent interleaved merge | 64,000 | 28,457 | 21,595 |
| UTF-16 offset round-trip queries | 4,096 | — | — |
| Malformed/truncated snapshots & OOB edits | 64 | — | — |

Each 16-byte operation record stores `(op_tag, author, char_idx, pos_scalar, pos_bytes, pos_utf16, width_bytes)`
so Hirsel indexes directly in Unicode scalars while `yrs` uses its native
`OffsetKind::Bytes`, verifying exact byte-for-byte UTF-8 and UTF-16 agreement.
Multi-byte codepoints include 2-byte (`é`, `λ`), 3-byte (`中`), and 4-byte
surrogate-pair (`😀`) scalars.

`verify` writes a canonical 126,410-byte oracle file (`peer.bin` / `hirsel.bin`)
containing the sequential document text, lengths, snapshot round-trip digests
(both `Plain` and `Deflate` on Hirsel; `v1` update on `yrs`), the 4-author
concurrent converged text and lengths, all 4,096 UTF-16 offset query results
(checked via `to16`/`from16` on Hirsel and UTF-16 scan on `yrs`), and a 64-bit
negative-case rejection mask (`0xffffffffffffffff`: 16 truncated snapshots,
16 corrupted snapshots, 16 out-of-bounds start deletes, and 16 out-of-bounds
overflow deletes).

`make check` verifies exact equality with `cmp peer.bin hirsel.bin` and
checks [corpus.sha256](corpus.sha256):

* `trace.bin`: `7382dd98d17aab7f2b08a8392d1d1c048758ae5d434535b268835f61997b4f56`
* `peer.bin` / `hirsel.bin`: `6f232c41b233cde0a0efd23396d50c0ddb3a9485725a931a0d16962a7bad2206`

[workload.json](workload.json) also pins unit counts and output digests for
all five timed rows (`680b8c221632a70263db2502d65d0f70be8fa1d3d9c32e10a3ca529d7fb670a6`
for sequential/materialize/snapshot-save/snapshot-load,
`c1c6ac73aa56aa4cbf2649534c13e4b4e2cbf5cbddbc22d3ee2470a5a9512bb6` for
remote-apply).

## Timing

For a standalone check, start in this directory and set `out` to an absolute
writable build directory. Use an available P-core number for `CPU`.

```bash
mkdir -p "$out"
"$HOME/.cache/hirsel/compiler-kit/hirsel" build hirsel --release --frozen \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
  --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" check
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

Both engines preload immutable traces, remote op streams, and serialized
snapshots before opening the FIFO-delimited `perf stat` window. Trace
generation, oracle hashing, startup, and teardown are excluded.
`sequential` runs 259,000 local edits (per-op `doc.transact_mut()` on `yrs`,
matching upstream `yrs/benches/benches.rs` so block coalescing runs on drop).
`remote-apply` applies 64,000 preloaded remote edits from 4 concurrent authors
to a clean replica. `materialize` reads the 97,913-byte UTF-8 document 256
times. `snapshot-save` encodes the uncompressed binary snapshot 128 times
(`crdt.save(..., Plain)` vs `encode_state_as_update_v1`). `snapshot-load`
decodes and rebuilds the full document from the snapshot 32 times.

[Raw pairs](measurements.tsv) were collected on 2026-12-29 on test host 5,
an Intel Core i9-13900 (`CPU=0`, Linux 7.0.0-22-generic, perf 7.0.14), Hirsel
kit `1af6fe6e6c1e7445b58a7b16ed99ea2d4a27f993` and `rustc 1.99.1`. Each pair
ran Hirsel then `y-crdt`, with pair 0 as warmup and pairs 1–5 summarized as
independent medians (totals per row). Every `cpu_core` counter ran at 100.00%
and `cpu_atom` stayed `<not counted>`. The box was shared (load 13 to 28), so
instructions repeat but cycles and times vary between pairs. Use the paired
ratios below to compare cycles.

| Row | Units | Engine | Instructions | Cycles | Kernel ns | Branch misses |
|---|---:|---|---:|---:|---:|---:|
| `sequential` | 259,000 | Hirsel | 419,956,158 | 145,925,888 | 44,284,172 | 423,895 |
| `sequential` | 259,000 | `y-crdt` | 12,233,063,688 | 10,468,803,116 | 2,979,884,258 | 10,165,048 |
| `remote-apply` | 64,000 | Hirsel | 309,394,304 | 116,345,684 | 36,439,827 | 638,655 |
| `remote-apply` | 64,000 | `y-crdt` | 347,209,551 | 198,261,065 | 51,854,758 | 451,173 |
| `materialize` | 256 | Hirsel | 19,631,141 | 5,504,401 | 1,307,941 | 2,437 |
| `materialize` | 256 | `y-crdt` | 39,746,783 | 39,840,363 | 8,816,323 | 137,520 |
| `snapshot-save` | 128 | Hirsel | 459,529,939 | 101,931,677 | 23,870,389 | 231,397 |
| `snapshot-save` | 128 | `y-crdt` | 337,296,614 | 110,377,655 | 24,300,082 | 1,413,600 |
| `snapshot-load` | 32 | Hirsel | 243,410,186 | 63,331,468 | 15,188,755 | 537,371 |
| `snapshot-load` | 32 | `y-crdt` | 809,460,454 | 322,466,967 | 83,519,435 | 4,022,029 |

A second comparison on the same box ran the previous pin
(`6a41054c4d35f8607dbe417ab24792d632f683c6`), this pin and `y-crdt` in
alternating order, 13 rounds for the snapshot rows, 9 for `remote-apply` and
`materialize` and 5 for `sequential`, each on one P-core. Medians of the paired
cycle ratios:

| Row | This pin / previous | This pin / `y-crdt` | Previous / `y-crdt` |
|---|---:|---:|---:|
| `sequential` | 1.005 | 0.013 | 0.016 |
| `remote-apply` | 0.988 | 0.575 | 0.565 |
| `materialize` | 0.998 | 0.127 | 0.125 |
| `snapshot-save` | 0.825 | 0.918 | 1.123 |
| `snapshot-load` | 0.991 | 0.199 | 0.198 |

Only `save` changed. Each pass over the runs is a loop without calls that stops
at the first run that needs more than the common case. Instructions fall by 12%
and branch misses by 70 to 80%. The saved bytes are the same.

## Compiler findings

Hirsel leads `y-crdt` on every row in cycles. `snapshot-save` still takes 1.36×
the instructions. Two compiler defects were found here, of which one is open:

* **`snapshot-load` → [x64-utf8-view-mixed-scalar](../../../mine/veins/x64-utf8-view-mixed-scalar/)**:
  fixed, and kept as a regression guard.
  [crdt.load](hirsel/crdt.hirsel#L815) calls `string.view_utf8` once on the
  saved text, which left AVX2 for a branchy scalar cascade at the first
  non-ASCII byte. Against an AVX2 Keiser-Lemire validator in C it took 3.922×
  the cycles; on kit `1af6fe6e6c1e` it takes 1.027×.
* **`snapshot-save` → [x64-reverse-strided-mul](../../../mine/veins/x64-reverse-strided-mul/)**:
  up to `ad2d62d`, `crdt.backwards` read 40-byte records back to front, and
  with its inlined `crdt.long` reads took 26.4% of total binary cycle samples.
  It now reads a list of 32-byte records, so the loop is gone from this
  workload, but the defect is still open. Inside
  `while k > 0 { k -= 1; let at = k * 40; ... list.word_le::[u64](runs, at + 32) ... list.word_le::[u64](runs, at) }`,
  Hirsel fails to strength-reduce `k * 40` into a decrementing pointer,
  emitting a 128-bit checked `mul` by 40 (`mov $0x28; mul; jo`), a checked
  `add $0x20; jb`, a loop-invariant `cmp $0x8; jb`, and per-iteration bounds
  checks, whereas GCC `-O3 -march=x86-64-v3` emits a 6-instruction
  `sub $0x28` pointer loop. The isolated vein measures **2.958× instructions**
  (1,192.00 vs 403.00/iter) and **2.266× cycles** (350.24 vs 154.57/iter).

One finding lies outside these rows and has no vein, since veins compare x86-64
code: in Wasm `std.crc32.update_bytes` takes one byte at a time through two
lookups in a 16-entry table. In Node 25.2.1 it is about 30% of an uncompressed
`crdt.save`, 0.42 to 0.45 ms for 104 KB. `core/core/crc32.hirsel` already has
tables for eight bytes at a time.

Both paired 7-repeat × 3-point P-core reductions are recorded in
[reductions.tsv](reductions.tsv) (test host 3, `CPU=2`, 100.00% `cpu_core`,
`cpu_atom` `<not counted>`).
