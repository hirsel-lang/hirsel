# Vx and Hirsel async head-to-head

This is a deliberately small, source-pinned comparison of four sibling tasks that
compute disjoint ranges and are joined before the enclosing scope ends. It is the
closest common contract currently available between Hirsel and Vx.

Vx is pinned to `vx-lang/Vx` revision
`3d946d1e72fe18a8c438c334a78c372ef4d18cdb`. The checkout is licensed under the
Apache License 2.0 with LLVM exceptions. Vx has no `async` or `await` syntax. Its
scoped `tasks { spawn { ... } }` construct is therefore compared with Hirsel's
structured `task.spawn` and `task.join` calls.

## Scope and limits

This is a task creation and join microbenchmark. It does not compare I/O parking,
bounded channels, cancellation, timer queues, allocator behaviour, or Vx's
`spawn on(Topology::CPU)` dispatch. Vx's published
`benchmarks/spawn_dispatch.vx` measures a different operation. A result from this
row must not be presented as a general async-runtime ranking.

The programs perform the same four range sums, use the same `N=4096` and
`rounds=64`, and publish the same operation count and checksum. The checksum is a
correctness oracle. `compare.py` refuses mismatched contracts or checksums before
reporting a time ratio.

## Source and receipt commands

Build Hirsel with the current kit and its package store, then run it once to
produce a JSON receipt. Build the pinned Vx checkout with its documented release
toolchain and run the Vx source to produce a receipt with the same fields. The
normalised receipt shape is

```json
 {"implementation":"hirsel|vx","revision":"...","case":"four-way-sum",
 "n":4096,"rounds":64,"ops":256,"checksum":536739840,"total_ns":12345}
```

The opt-in runner lives outside the Hirsel repository so this benchmark does not
add Python or shell tooling to the language tree. Run it with a Vx checkout at the
pinned revision:

```sh
/workspace/code/hirsel-briefs/vx-async-head-to-head/run.sh /tmp/vx-async-receipt
```

It builds the Hirsel fixture, builds Vx from `VX_ROOT`, and writes raw output and
normalised receipts under the supplied directory. To compare already-normalised
receipts directly, use the same external harness:

```sh
python3 /workspace/code/hirsel-briefs/vx-async-head-to-head/compare.py \
  hirsel.json vx.json --out comparison.json
```

`comparison.json` records both inputs, the exact contract, and `vx_over_hirsel`
for the supplied wall-clock measurements. It does not claim that a run is
portable across CPUs or allocators.

The Vx source is intentionally kept here as a benchmark fixture. It is not a
vendored compiler or runtime and it is not part of Hirsel's build graph.

