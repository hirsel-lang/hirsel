# Fugue text CRDT editing, convergence and snapshots

Run `bash hirsel-perf/run --rows crdt-fugue-text-replay` on Linux x86-64-v3.
Append `/sequential`, `/remote-apply`, `/materialize`, `/snapshot-save` or
`/snapshot-load` to select a row. Setup builds both drivers and verifies the
**entire** corpus before any timed row runs.

[crdt.hirsel](hirsel/crdt.hirsel) and [collab.hirsel](hirsel/collab.hirsel)
are exact copies from `hirsel-lang/crdt` at
`6a41054c4d35f8607dbe417ab24792d632f683c6` (`packages/crdt/{crdt,collab}.hirsel`).
Their SHA-256 digests are
`3d5494138bd726f40bf93cf21bbcbb7f013c0e1a97300520b4e758c7b39d5da4` and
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

[Raw pairs](measurements.tsv) were collected on 2026-12-29 on `bazelbox-05`,
an Intel Core i9-13900 (`CPU=0`, Linux 7.0.0-22-generic, perf 7.0.14), Hirsel
kit `243a7f4e4a1d802670a5996f8b933bb875595ead` and `rustc 1.99.1`. Each pair
ran Hirsel then `y-crdt`, with pair 0 as warmup and pairs 1–5 summarized as
independent medians (totals per row). Every `cpu_core` counter ran at 100.00%
and `cpu_atom` stayed `<not counted>`. The box was shared (load 15 to 27), so
instructions repeat but cycles and times vary between pairs. Use the paired
ratios below to compare cycles.

| Row | Units | Engine | Instructions | Cycles | Kernel ns | Branch misses |
|---|---:|---|---:|---:|---:|---:|
| `sequential` | 259,000 | Hirsel | 420,672,765 | 171,375,657 | 50,160,563 | 457,277 |
| `sequential` | 259,000 | `y-crdt` | 12,233,064,050 | 12,566,859,990 | 3,473,906,469 | 7,979,267 |
| `remote-apply` | 64,000 | Hirsel | 303,555,521 | 142,986,557 | 36,575,765 | 757,673 |
| `remote-apply` | 64,000 | `y-crdt` | 347,209,560 | 225,813,747 | 59,371,059 | 457,301 |
| `materialize` | 256 | Hirsel | 19,592,721 | 5,576,584 | 1,446,066 | 2,852 |
| `materialize` | 256 | `y-crdt` | 39,746,783 | 38,592,383 | 9,459,471 | 135,827 |
| `snapshot-save` | 128 | Hirsel | 532,337,373 | 127,288,694 | 46,305,371 | 775,456 |
| `snapshot-save` | 128 | `y-crdt` | 337,296,620 | 113,993,630 | 31,434,417 | 1,490,059 |
| `snapshot-load` | 32 | Hirsel | 286,318,857 | 90,530,248 | 35,744,103 | 1,127,133 |
| `snapshot-load` | 32 | `y-crdt` | 809,460,486 | 330,999,252 | 94,872,417 | 4,005,901 |

A second comparison on the same box ran the previous pin
(`ad2d62d59fb09c0c81545a1dc480470185d8a9c8`), this pin and `y-crdt` in rotated
order, 13 rounds for the snapshot rows and 9 for the others, each on one
P-core. Medians of the paired cycle ratios:

| Row | This pin / previous | This pin / `y-crdt` | Previous / `y-crdt` |
|---|---:|---:|---:|
| `sequential` | 0.997 | 0.010 | 0.010 |
| `remote-apply` | 0.986 | 0.564 | 0.570 |
| `materialize` | 1.004 | 0.141 | 0.142 |
| `snapshot-save` | 0.843 | 1.132 | 1.353 |
| `snapshot-load` | 0.996 | 0.280 | 0.275 |

Only `save` changed. It picks the short way to the next run and the width of a
counter by selects, and looks for a resumed run's right origin among the runs
that were resumed around it. Instructions fall by 1.6% and branch misses by
half. The saved bytes are the same.

## Compiler findings

Hirsel leads `y-crdt` on every row but `snapshot-save` (1.13× cycles). One open
compiler defect remains in the timed regions, and one was found in an earlier
pin:

* **`snapshot-load` → [x64-utf8-view-mixed-scalar](../../../mine/veins/x64-utf8-view-mixed-scalar/)**:
  [crdt.load](hirsel/crdt.hirsel#L719) calls `string.view_utf8` once on the
  saved text, and `utf8_valid` takes about 17% of the timed kernel. (Pin
  `f000b51` called it on each leaf in `crdt.read`, where it was ~85% of
  `materialize`.) Its AVX2 fast path checks only for all-ASCII; on the first
  non-ASCII byte it executes `vzeroupper` and falls into a branchy scalar
  byte-by-byte cascade (`lea -0xc2(%rax)`, `lea -0xe0(%rax)`,
  `lea -0xf0(%rax)`) for every multi-byte scalar, never returning to AVX2.
  `string.is_utf8` runs core's vector validator instead, so the two public
  checks of one property differ in speed. The isolated vein compares
  `string.view_utf8` against a 30-line AVX2 Keiser-Lemire UTF-8 validator in C:
  **3.677× instructions** (7,318.00 vs 1,990.00/iter) and **3.922× cycles**
  (2,762.62 vs 704.44/iter).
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
[reductions.tsv](reductions.tsv) (`bazelbox-03`, `CPU=2`, 100.00% `cpu_core`,
`cpu_atom` `<not counted>`).
