# `List` and `Bytes` Collections (`collections`)

Original Hirsel microbenchmarks and held-out multi-operation consumer for `List` and `Bytes`.

## Rows

| Row | Tier | Coverage |
|---|---|---|
| `list-write-fixed` | `list-write` | Fixed-count indexed writes in counted loops |
| `list-write-dynamic` | `list-write` | Runtime-supplied dynamic length, stride, and tail indexed writes |
| `list-push-fixed` | `list-push` | Fixed-count growing `list.push` from empty through geometric reallocations |
| `list-push-dynamic` | `list-push` | Dynamic counts crossing explicit growth/reallocation edges and pre-sized overflow |
| `list-push-pop-fixed` | `list-push-pop` | Fixed-count push/pop sawtooth waves draining to empty |
| `list-push-pop-dynamic` | `list-push-pop` | Dynamic push/pop waves with `truncate`, `clear`, empty-pop edge, and regrow |
| `bytes-append-fixed` | `bytes-append` | Fixed-count `Bytes` chunk appends and byte pushes from empty |
| `bytes-append-dynamic` | `bytes-append` | Dynamic chunk sizes (0B empty, 1B, odd/power-of-two edges up to 513B) |
| `consumer-frame-log` | `consumer` | Held-out framed-record log batcher, rollback stack, and live-key compactor |

## Full-Output Oracle

- Outside the timed loop (`kernel_ns`), each run hashes the entire final `List`/`Bytes` state with SHA-256 and checks `/ops`, `/final_len`, and `/sha256` against pinned expectations in `workload.json`.
- `setup` additionally dumps the raw full output of every row to disk and verifies every byte independently with `sha256sum`.

## Measurement & Manual Invocation

Measured through `tools/perf/portable` with `perf stat --no-big-num -x ';'` (`LC_ALL=C`, 100% active, `setarch -R`, P-core pinning). `instructions:u` decides regressions; noisy wall/cycle drift is reported as `inconclusive` and never dropped.

```sh
export HIRSEL="$HOME/.cache/hirsel/compiler-kit/hirsel"
"$HIRSEL" run tools/perf/portable --frozen --release --dir / \
  --grant Tasks --grant Clock --grant Stdout --grant Stderr \
  --grant 'Exec=tools/perf/portable/exec.policy shell' -- \
  "$BUNDLE_ROOT" "$PATH" "${HOME:-/}" --rows collections
```
