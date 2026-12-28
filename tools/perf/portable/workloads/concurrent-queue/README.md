# Concurrent MPMC queue

Run `bash hirsel-perf/run --rows concurrent-queue` on Linux x86-64 with C++17 (`c++`), GNU Make,
AVX2, and at least eight CPUs. The Hirsel driver calls `runner.mpmc_queue` from the toolchain
`runner@1` package.

Rows vary producer/consumer counts (`1, 2, 4, 8`), queue capacities (`64, 1,024, 65,536`), and
fixed inline payload sizes (`0, 8, 64, 256` bytes) across `1,000,000` events per timed run under
identical pinned CPUs (`0,2` for `1p1c`, `0,2,4,6` for `2p2c`, `0,2,4,6,8,10,12,14` for `4p4c`/`8p8c`). Thread/unit creation, SplitMix64 schedule and payload-pool
preloading, warmup, oracle verification, and teardown stay outside the timed and perf-counted
window.

## Peer

The peer is [cameron314/concurrentqueue](https://github.com/cameron314/concurrentqueue/tree/9afb99746f0f5fc94ac8aef737053ae0481ba8d1)
(`v1.0.5`), vendored under its [dual BSD/Boost licence](third_party/concurrentqueue/LICENSE.md).
It builds with `c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -pthread` and uses explicit
`ProducerToken` and `ConsumerToken` handles.

## Corpus & Oracle

Both engines derive identical producer schedules and 4,096-entry payload pools from SplitMix64 seed
`0x6d2b79f5`, pinning every `(producer, seq)` event id and payload. Setup (`make check`) compares
Hirsel and `concurrentqueue` outputs byte-for-byte across:

- Bounded capacity refusals, blocking bursts, and final emptiness (`refuse`) for capacities `64`,
  `1,024`, and `65,536` and payloads `0, 8, 64, 256` bytes.
- All 16 `(P, C)` combinations in `{1, 2, 4, 8} x {1, 2, 4, 8}` and all `(cap, payload)`
  combinations (`check`), verifying exact completion counts, per-producer FIFO ordering, exact
  payload bytes, final queue emptiness, and canonical ordered `(producer, seq, enqueue_ordinal,
  dequeue_ordinal, event_id, payload_hash)` oracle digests.
