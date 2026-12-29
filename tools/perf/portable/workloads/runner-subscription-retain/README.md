# Runner subscription retain (`runner-subscription-retain`)

Benchmarks the three coupled `list.retain` predicates from `core/programs/runner/runner-subscriptions.hirsel` (`refuse_unfit_completes`) against pinned Rust `1.94.0` (`4a4ef493e3a1488c6e321570238084b38948f6db`) `Vec::retain`, plus explicit-loop controls in both languages (`hirsel-loop`, `rust-loop`).

## What it measures

1. `content.rows`: `!map.contains(generations, row.sub)` over owned `SubRow { sub: u32, key: Bytes, value: Option[Bytes] }` (16-byte keys, alternating `None` / 64-byte `Some(Bytes)` values, scattered row order across 4 rows per subscription).
2. `content.generations`: mutable capture of `generations: Map[u32, u64]` recording each refused subscription's generation stamp `(u32, u64)` while removing matched stamps.
3. `content.due`: `!map.contains(generations, due)` over `List[u32]` (every third subscription ID due).

All three passes preserve exact survivor order and include removal drops inside the timed `perf_window`. Fresh owned copies of `Content` and seeded `Map[u32, u64]` / `HashMap<u32, u64>` are prepared before timing starts; surviving state teardown, rendering, and verification happen after timing stops.

## Corpus & oracle

- Frozen deterministic binary fixtures (`RSRBAT01`) verified by `corpus.sha256`:
  - `64`, `1024`, and `16384` subscriptions × 5 reject patterns (`none`, `every16`, `alt`, `half`, `all`) = 15 timed rows (each scaled to 524,288 rows = 699,008 items per sample: `2048`, `128`, and `8` fresh batches respectively), plus `n0-empty`.
  - Includes scattered row order and an absent generation stamp (`idx = 16` when `n_subs > 16`, else `0`, refused in every non-`none` pattern and verified to yield `0u64`).
- Oracle (`answers.txt`): independent stable partition by refused ID matching every surviving key, optional value, stamp, and due ID in exact order, plus every refused ID's generation in refusal order (`0` when absent), checked across `n0-empty` and all 15 cases for both scoped and explicit-loop engines in Hirsel and Rust.

## Pinned peer & diagnostics

- Peer toolchain: `rustc 1.94.0` (`4a4ef493e3a1488c6e321570238084b38948f6db`), downloaded and SHA-256 verified via `rustc-1.94.0.sha256` into `$HOME/.cache/hirsel-bench-peers/rustc-1.94.0`.
- Peer flags: `rustc 1.94.0 --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
- Built-in diagnostic modes (both `hirsel` and `peer`): `run-probe` (map probes only), `run-callback` (O(1) mask + scoped `retain`), and `run-callback-loop` (O(1) mask + explicit loop) to isolate scoped-callback overhead from hash-map probes.
