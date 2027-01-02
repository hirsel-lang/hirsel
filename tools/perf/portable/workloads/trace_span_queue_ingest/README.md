# Trace Context, span recording and bounded export

[Hirsel trace](https://github.com/hirsel-lang/trace/tree/72249e98a5734ca0847922703600e911001637bc)
and [OpenTelemetry Rust SDK 0.33.1](https://github.com/open-telemetry/opentelemetry-rust/tree/372ebbc74d4dba71bb9820732f57f7316b4e7a1e)
process the same preloaded headers, event fields and frames. The portable
selection is `--rows trace_span_queue_ingest`. Setup fetches the pinned
SDK into an empty directory and uses Cargo with the locked dependencies
for the peer. Both releases target x86-64-v3. To reproduce the complete
untimed comparison from this directory, run

```bash
out=$(mktemp -d)
"$HIRSEL" build hirsel --frozen --package-store ../../../../../core/vendor \
    --target-cpu x86-64-v3 --grant Args --grant Tasks --grant Cores=8 \
    --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" check
```

[The generator](corpus.rs) consumes one SplitMix64 sequence from seed
`0x54524143`. [Input hashes](corpus.sha256) cover all three files. Setup
compares the two full byte streams for each case with `cmp` and verifies
[the reference hashes](answers.sha256). The reference comes solely from
the SDK, the W3C rules and the JSONL format. Each sample checks its answer
again after disabling counters. The [laws](hirsel/laws.hirsel) use hand
worked examples, including exact JSON bytes and the SHA-256 of a refused
parent. Startup, input, verification, hashing and output are outside the
measurement window.

## Headers

Each of 65,536 pairs contains a traceparent and vendor state. Each group
of 16 has seven ordinary pairs and nine variations. These cover version
ff, zero trace and parent IDs, non-hex text, a short trace ID, duplicate
vendors, an extension on version 00, a future version with an extension
and an uppercase state key. The drivers discard the state of a refused
parent. A bad state leaves a valid parent intact.

The answer contains the received 16-byte trace ID, 8-byte span ID and flag
byte, the reinjected Level 1 parent, a space, the ordered state and LF.
A refused parent contributes `!\n`. A refused state contributes `!` in
the state field. Generated flags are 00 or 01. The laws check preservation
of received reserved bits and clearing them on reinjection separately.

[W3C Trace Context](https://www.w3.org/TR/trace-context/) and the
[published cases](https://github.com/w3c/trace-context/blob/acab820be9db7b3433668baa5cdd43f57f4c4be0/test/test.py)
take precedence. The pinned propagator accepts a 31-digit trace ID and
retains a repeated state key. The untimed `vectors` pass confirms those
two SDK behaviors, then requires rejection of the first parent and of
the second state. The timed `headers` pass omits both groups of 4,096
before the window. It measures extraction and injection on the remaining
57,344 pairs, including common refusals.

## Spans and logs

Each of 500,000 little-endian words supplies two blob bytes, a signed
32-bit count, a hit bit, seven bits for a half-integer ratio and a final
byte selecting get or set. Each pair of words drives a root and a child,
one event each. Pair zero starts at the Unix epoch. Subsequent pairs
start ten nanoseconds apart. Trace IDs count from one and span IDs from
one in creation order.

Hirsel calls `root`, `child`, `event`, `encode_line` and `export_span`.
The SDK uses deterministic IDs, an always-on sampler, explicit start,
event and end times, and one synchronous span processor. The SDK has no
Hirsel JSONL exporter. The [adapter](peer.rs) writes a child log from the
actual child context, then the processor writes child and root lines
from the completed SDK spans using the [documented format](https://github.com/hirsel-lang/trace/blob/72249e98a5734ca0847922703600e911001637bc/README.md).
The SDK stores the two blob bytes in an integer attribute. The adapter
converts them back to little-endian bytes and writes padded base64.
All field keys are already sorted and the two route strings need no
escaping. The timed work includes recording and writing all 750,000
lines into preallocated memory. The checked output is 218,811,998 bytes.

## Queue

Each event has a prebuilt 57-byte JSON line containing its span ID and
the complete field word as hex. The 1, 4 and 8 producer cases partition
these frames round-robin. Producers start behind a barrier. Each wave
allows 2,000 offers into a 2,048-slot channel and waits for the drain
before releasing the next wave. Both engines finish 250 waves, including
the last partial export batch and producer joins, inside the window.

Hirsel sends indices with `conn.try_send`. A single owner copies each
referenced line into `trace.queue`, then copies `pending` to the memory
sink and calls `advance` every 512 frames and at each wave boundary.
One producer shares the drain's core budget. The others use
`task.spawn_unit_on`. The SDK requires a whole `SpanData` per offer.
Each prebuilt span borrows its line through its name. The batch processor
uses its own worker, a 512-span export limit, a 60-second delay and
`force_flush` at each wave boundary. The exporter copies the borrowed
lines to a memory sink. Neither path allocates a string per offer or
transmits anything over the network.

After join, every case requires 500,000 offers, 500,000 drained frames,
zero queued and zero dropped. The SDK exposes no drop counter here, so
the driver requires all offered IDs after flush and shutdown. On both
sides, per-producer sequence checks precede reordering by ID. Every
reordered byte must match the input. The laws also exercise a full byte
queue, refusal, reuse after drain, duplicate IDs and corrupted payloads.

## Smoke on 29 December 2026

The portable runner passed preparation and all five measured rows on
one shared AMD EPYC 7401P with rustc 1.99.0 and shared compiler kit
`243a7f4e4a1d802670a5996f8b933bb875595ead`. The kit predates
`c987ede2e92`, `34ce586d276` and `5c24fc10537`. The allowed CPUs were
13, 14, 23, 28, 34, 35, 36 and 44 on distinct cores. Serial rows pinned
both engines to CPU 13. One warm-up pair preceded five alternating pairs.
The table gives medians with FIFO-controlled user-space counters.
Load rose from 26.74 to 34.99. Idle-host, drift and freshness requirements
were unverified. These results do not qualify for a speed claim.

| Row | Engine | ms | Instructions | Cycles | Range in ms |
|---|---|---:|---:|---:|---:|
| headers | Hirsel | 71.74 | 238,354,225 | 152,960,672 | 48.54–73.42 |
| headers | Rust | 101.75 | 442,849,423 | 245,440,494 | 67.67–112.16 |
| spans | Hirsel | 1,857.09 | 5,155,746,453 | 3,454,830,263 | 1,483.32–3,114.85 |
| spans | Rust | 1,997.69 | 6,231,805,468 | 4,373,248,547 | 1,597.84–2,819.80 |
| queue-1 | Hirsel | 105.53 | 339,496,303 | 189,096,846 | 85.66–228.72 |
| queue-1 | Rust | 276.30 | 482,475,670 | 473,062,196 | 197.25–321.89 |
| queue-4 | Hirsel | 395.45 | 492,936,898 | 420,218,446 | 179.79–901.98 |
| queue-4 | Rust | 346.39 | 492,425,882 | 1,682,264,829 | 304.35–450.12 |
| queue-8 | Hirsel | 386.79 | 477,893,677 | 535,017,549 | 230.93–835.29 |
| queue-8 | Rust | 418.88 | 488,391,207 | 1,050,400,350 | 339.97–728.77 |

The four-producer median was 14.2% longer for Hirsel. A separate
five-pair smoke pinned to CPUs 44, 28, 23 and 36 gave 120.39 ms for
Hirsel and 283.84 ms for Rust. The timing order was sensitive to the
host and affinity.

Nine alternating pairs of FIFO-controlled `perf record -e cycles:u -F 997`
profiles on the eight-CPU mask collected 6,434 Hirsel and 7,909 Rust
samples for four producers. Weighted by sample period, the largest
identified Hirsel cost was the connection send path at
[the producer](hirsel/queue.hirsel#L12). At the measured kit revision,
[send_copy](https://github.com/hirsel-lang/hirsel/blob/243a7f4e4a1d802670a5996f8b933bb875595ead/runtime/hirsel-direct-shells/kernel/base/channel.hirsel#L869)
accounted for 23.07%, [spin_lock_slow](https://github.com/hirsel-lang/hirsel/blob/243a7f4e4a1d802670a5996f8b933bb875595ead/runtime/hirsel-direct-shells/kernel/base/memory_locks.hirsel#L28)
for 19.83% and [hirsel_core_conn_send](https://github.com/hirsel-lang/hirsel/blob/243a7f4e4a1d802670a5996f8b933bb875595ead/runtime/hirsel-direct-shells/kernel/variants/unobserved/channel.hirsel#L118)
for 19.21%. The sampled runtime takes the channel lock on each send.
Unresolved symbols covered 17.51% in Hirsel and 59.14% in Rust.
These CPU samples cannot explain all elapsed time on a shared host.
No change to the trace library, runtime or compiler followed.
