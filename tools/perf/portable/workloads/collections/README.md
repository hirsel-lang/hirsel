# `List` and `Bytes` Collections (`collections`)

Each row compares Hirsel `List` or `Bytes` with safe Rust `Vec` on a single core. Both engines start with the same capacity and inputs, perform the same updates, and feed the same data into the next pass. The runner records the Rust compiler version. Both builds target `x86-64-v3`.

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
- `make check` compares the two dumps byte for byte, verifies both digests with `sha256sum`, and repeats the comparison for seven additional cases covering tails, small sizes and non-unit strides.
- The Rust peer uses the same local digest helper as `std_http_date_codec/peer.rs`, isolated in `sha256.rs` to keep this workload self-contained.

## Measurement & Manual Invocation

The portable runner alternates engines after one warmup. Each engine runs five measured samples on the first CPU in the caller's affinity mask. Use an idle performance core on hybrid hosts. The user instruction and cycle counts include process startup, final serialization and hashing. `kernel_ns` covers the collection work alone. Use the row's `/ops` check as the denominator for per-operation costs. For append rows, each appended byte counts as one operation.

```sh
export HIRSEL="$HOME/.cache/hirsel/live/hirsel"
"$HIRSEL" run tools/perf/portable --frozen --release --dir / \
  --grant Tasks --grant Clock --grant Stdout --grant Stderr \
  --grant 'Exec=tools/perf/portable/exec.policy shell' -- \
  "$BUNDLE_ROOT" "$PATH" "${HOME:-/}" --rows collections
```
