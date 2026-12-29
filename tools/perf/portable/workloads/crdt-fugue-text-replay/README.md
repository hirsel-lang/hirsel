# Fugue text CRDT editing, convergence and snapshots

Run `bash hirsel-perf/run --rows crdt-fugue-text-replay` on Linux x86-64-v3.
Append `/sequential`, `/remote-apply`, `/materialize`, `/snapshot-save` or
`/snapshot-load` to select a row. Setup builds both drivers and verifies the
**entire** corpus before any timed row runs.

[crdt.hirsel](hirsel/crdt.hirsel) and [collab.hirsel](hirsel/collab.hirsel)
are exact copies from `hirsel-lang/crdt` at
`ad2d62d59fb09c0c81545a1dc480470185d8a9c8` (`packages/crdt/{crdt,collab}.hirsel`).
Their SHA-256 digests are
`347213b3f679aed9d670bc9ab004ebbc0aaac10586058465609557ed96de8537` and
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
and `cpu_atom` stayed `<not counted>`. Other work kept every P-core pair of
the box about 80% busy, so instructions repeat but cycles and times vary by up
to 1.7× between pairs. Use the paired ratios below to compare cycles.

| Row | Units | Engine | Instructions | Cycles | Kernel ns | Branch misses |
|---|---:|---|---:|---:|---:|---:|
| `sequential` | 259,000 | Hirsel | 420,672,768 | 175,723,500 | 52,513,915 | 456,577 |
| `sequential` | 259,000 | `y-crdt` | 12,233,063,829 | 10,907,939,204 | 3,306,501,159 | 10,258,892 |
| `remote-apply` | 64,000 | Hirsel | 303,555,517 | 100,120,908 | 31,075,552 | 751,584 |
| `remote-apply` | 64,000 | `y-crdt` | 347,209,580 | 283,280,151 | 84,501,980 | 464,224 |
| `materialize` | 256 | Hirsel | 19,592,720 | 7,605,975 | 2,268,558 | 3,656 |
| `materialize` | 256 | `y-crdt` | 39,746,790 | 59,193,623 | 16,633,429 | 313,940 |
| `snapshot-save` | 128 | Hirsel | 541,117,354 | 158,207,949 | 46,075,938 | 1,639,918 |
| `snapshot-save` | 128 | `y-crdt` | 337,296,621 | 112,090,958 | 32,176,120 | 1,424,596 |
| `snapshot-load` | 32 | Hirsel | 286,318,423 | 89,336,756 | 24,816,488 | 1,088,427 |
| `snapshot-load` | 32 | `y-crdt` | 809,460,466 | 325,202,654 | 105,603,561 | 4,027,784 |

A second comparison on `bazelbox-03` ran the previous pin
(`f000b51e1b5974c3f30d5146ff956a3c8eabf1c8`), this pin and `y-crdt` in rotated
order, 11 rounds, each round of a row on one P-core. Medians of the paired
cycle ratios:

| Row | This pin / previous | This pin / `y-crdt` | Previous / `y-crdt` |
|---|---:|---:|---:|
| `sequential` | 1.021 | 0.015 | 0.015 |
| `remote-apply` | 1.027 | 0.520 | 0.521 |
| `materialize` | 0.033 | 0.126 | 3.828 |
| `snapshot-save` | 0.984 | 1.343 | 1.351 |
| `snapshot-load` | 0.718 | 0.295 | 0.399 |

The previous pin kept leaf text as `Bytes` and checked its UTF-8 on every
read. This pin keeps it as `String`, so a read only copies, and it counts
scalars and UTF-16 units a word at a time.

## Compiler findings

Hirsel leads `y-crdt` on every row but `snapshot-save` (1.34× cycles). Two open
compiler defects remain in the timed regions:

* **`snapshot-load` → [x64-utf8-view-mixed-scalar](../../../mine/veins/x64-utf8-view-mixed-scalar/)**:
  [crdt.load](hirsel/crdt.hirsel#L513) calls `string.view_utf8` once on the
  saved text, and `utf8_valid` takes about 17% of the timed kernel. (The
  previous pin called it on each leaf in `crdt.read`, where it was ~85% of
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
  [crdt.backwards](hirsel/crdt.hirsel#L439) plus its inlined `crdt.long`
  reads accounted for 26.4% of total binary cycle samples. Inside
  `while k > 0 { k -= 1; let at = k * 40; ... list.word_le::[u64](runs, at + 32) ... list.word_le::[u64](runs, at) }`,
  Hirsel fails to strength-reduce `k * 40` into a decrementing pointer,
  emitting a 128-bit checked `mul` by 40 (`mov $0x28; mul; jo`), a checked
  `add $0x20; jb`, a loop-invariant `cmp $0x8; jb`, and per-iteration bounds
  checks, whereas GCC `-O3 -march=x86-64-v3` emits a 6-instruction
  `sub $0x28` pointer loop. The isolated vein measures **2.958× instructions**
  (1,192.00 vs 403.00/iter) and **2.266× cycles** (350.24 vs 154.57/iter).

Both paired 7-repeat × 3-point P-core reductions are recorded in
[reductions.tsv](reductions.tsv) (`bazelbox-03`, `CPU=2`, 100.00% `cpu_core`,
`cpu_atom` `<not counted>`).
