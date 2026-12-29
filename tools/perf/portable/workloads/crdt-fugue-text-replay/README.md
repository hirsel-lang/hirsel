# Fugue text CRDT editing, convergence and snapshots

Run `bash hirsel-perf/run --rows crdt-fugue-text-replay` on Linux x86-64-v3.
Append `/sequential`, `/remote-apply`, `/materialize`, `/snapshot-save` or
`/snapshot-load` to select a row. Setup builds both drivers and verifies the
**entire** corpus before any timed row runs.

[crdt.hirsel](hirsel/crdt.hirsel) and [collab.hirsel](hirsel/collab.hirsel)
are exact copies from `hirsel-lang/crdt` at
`f000b51e1b5974c3f30d5146ff956a3c8eabf1c8` (`packages/crdt/{crdt,collab}.hirsel`).
Their SHA-256 digests are
`4fafecc4369a5d99c653beb83faa736b2b9047f1dd7f1475a868b3832e545980` and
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

[Raw pairs](measurements.tsv) were collected on 2026-12-29 on `bazelbox-03`,
an Intel Core i9-13900 (`CPU=2`, Linux 7.0.0-22-generic, perf 7.0.14), Hirsel
kit `243a7f4e4a1d802670a5996f8b933bb875595ead` and `rustc 1.99.0`. Each pair
ran Hirsel then `y-crdt`, with pair 0 as warmup and pairs 1–5 summarized as
independent medians (totals per row). Every `cpu_core` counter ran at 100.00%
and `cpu_atom` stayed `<not counted>`.

| Row | Units | Engine | Instructions | Cycles | Kernel ns | Branch misses |
|---|---:|---|---:|---:|---:|---:|
| `sequential` | 259,000 | Hirsel | 427,000,516 | 94,195,721 | 21,254,314 | 512,618 |
| `sequential` | 259,000 | `y-crdt` | 12,233,062,678 | 9,541,996,572 | 2,102,243,305 | 2,479,321 |
| `remote-apply` | 64,000 | Hirsel | 295,280,625 | 86,874,286 | 19,807,738 | 757,000 |
| `remote-apply` | 64,000 | `y-crdt` | 347,209,542 | 190,120,808 | 44,260,684 | 450,615 |
| `materialize` | 256 | Hirsel | 160,866,104 | 167,608,143 | 41,530,983 | 3,721,480 |
| `materialize` | 256 | `y-crdt` | 39,746,784 | 40,128,549 | 9,683,766 | 150,177 |
| `snapshot-save` | 128 | Hirsel | 544,427,833 | 156,090,439 | 79,006,234 | 1,700,158 |
| `snapshot-save` | 128 | `y-crdt` | 337,296,619 | 110,920,679 | 25,892,090 | 1,420,192 |
| `snapshot-load` | 32 | Hirsel | 351,052,984 | 126,283,733 | 35,387,271 | 2,279,836 |
| `snapshot-load` | 32 | `y-crdt` | 809,460,527 | 330,312,676 | 145,094,552 | 4,036,301 |

## Compiler findings

Hirsel leads `y-crdt` on `sequential` (0.01× cycles), `remote-apply` (0.46×
cycles), and `snapshot-load` (0.38× cycles), and trails on `materialize`
(4.18× cycles, 24.8× branch misses) and `snapshot-save` (1.41× cycles).
`perf record` and disassembly on `bazelbox-03` isolated two open compiler
defects that directly explain both lagging rows:

* **`materialize` → [x64-utf8-view-mixed-scalar](../../../mine/veins/x64-utf8-view-mixed-scalar/)**:
  [crdt.read](hirsel/crdt.hirsel#L1734) calls `string.view_utf8` on each text
  leaf slice. `utf8_valid` accounted for 52.8% of total binary cycle samples
  (~85% of the timed kernel) and >90% of branch misses. Its AVX2 fast path
  checks only for all-ASCII; on the first non-ASCII byte it executes
  `vzeroupper` and falls into a branchy scalar byte-by-byte cascade
  (`lea -0xc2(%rax)`, `lea -0xe0(%rax)`, `lea -0xf0(%rax)`) for every
  multi-byte scalar, never returning to AVX2. The isolated vein compares
  `string.view_utf8` against a 30-line AVX2 Keiser-Lemire UTF-8 validator in C:
  **3.677× instructions** (7,318.00 vs 1,990.00/iter) and **3.922× cycles**
  (2,762.62 vs 704.44/iter).
* **`snapshot-save` → [x64-reverse-strided-mul](../../../mine/veins/x64-reverse-strided-mul/)**:
  [crdt.backwards](hirsel/crdt.hirsel#L436) plus its inlined `crdt.long`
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
