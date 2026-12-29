# lru-cache-generic

The generic `Lru[K, V]` of `hirsel.ai/collections` against `lru-rs` 0.19.3
(`bb5faae7b9a1ec7df29bb797905331d54d2b1029`), both compiled for `x86-64-v3` and
run on one thread.

## Rows

A row is `PAIR-TRACE-CAPACITY`, for every combination of:

| Part | Values |
|---|---|
| Pair | `u64-u64`, `string-u64`, `string-bytes` |
| Trace | `zipf`: keys drawn with s = 1.05 from eight per entry of capacity. `scan`: half of each period draws that way, and the other half walks another eight keys per entry in order |
| Capacity | 256, 4,096 and 65,536 entries |

A trace has 2,000,000 operations: 65 % `get`, 20 % `put`, 10 % `peek`, 4 %
`pop` and 1 % `pop_lru`. A pass runs the whole trace on a new cache. Smaller
capacities take more passes, and both engines take the same number.

## Corpus and oracle

`hirsel generate` makes the six traces from SplitMix64 seed `0x4c525531`.
`corpus.sha256` holds their digests.

`log` prints the outcome of every operation, the counters, and the final keys
and values from most to least recently used. It stops when a cache holds more
than its capacity. `answers.txt` holds the SHA-256 of `lru-rs`'s log for the 18
rows and for each pair at capacities 0 and 1. Setup compares both engines with
it before a row is timed. A timed run also reports its hits, displaced and
removed entries, `pop_lru` results and a sum over the values it met, which must
be equal on both sides.

## Timed

The trace and the pools of keys and values are in memory before the timer
starts. The timer covers building the cache, every operation, the copies of keys
and values that `put` stores, the drop of each evicted, replaced or removed
entry, and the drop of the full cache.

## Differences between the engines

- `lru-rs` has no cache of capacity 0, since its constructor takes a
  `NonZeroUsize`. The peer rejects every entry itself at capacity 0, so that log
  checks Hirsel against the adapter, not against `lru-rs`.
- `Bytes` is `Vec<u8>` in the peer.
- The peer allocates with glibc `malloc`, and Hirsel with its own allocator.
- The peer hashes with `foldhash` and a fixed seed. Hirsel uses the hash of `Map`.
- `get` lends the value on both sides.
