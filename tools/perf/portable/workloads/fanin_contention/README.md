# Matched fan-in and contention

Run these commands from an unpacked portable bundle outside the checkout.

```sh
bash hirsel-perf/run --rows fanin-contention/smoke
bash hirsel-perf/run --rows fanin-contention
```

Setup needs Rust and Cargo 1.99.x, Go 1.27.5, and access to the locked crates
through Cargo's cache, a configured vendor directory or the registry. It copies
the Tokio 1.53.2 project into the bundle's scratch area before building. Missing
toolchains or fewer than four available CPUs from the mask give `UNMET`.
For a new host, check that CPUs 0,2,8,10 are distinct physical cores and
performance cores on a hybrid CPU. If necessary change the mask before packing, in the
prerequisite and all three commands together. The bundle records the change
in the workload digest.

Hirsel uses `spawn_unit` and bounded connections, with the worker pool sized
from the four-CPU affinity mask. Tokio runs the coordinator and children on
four pool workers. Go uses GOMAXPROCS=4. Each engine runs once for warmup and
three times for measurement. The runner rotates the starting engine.

## Rows and observations

* **fanout** shares one four-slot queue across p producers. The receiver waits
  for every producer to start before draining. Each ID must be the next in its
  producer's range. Latency spans the send attempt through receipt, including
  time waiting for space. Each run delivers 16,384 messages.
* **cancel** starts p senders, p empty-queue receivers and p one-minute timer
  waiters per wave. Each sender fills its own four-slot queue and announces
  its fifth offer. The coordinator waits for every announcement, cancels and
  joins all tasks, then drains and checks each queue through closure. The
  fifth offer has no space until the sender has exited. The row times the
  4,096 accepted messages through drain, including cancellation and join.
  Dropped counts pending offers. Accepted sends must all arrive in order.
* **timers** gives each of p producers eight timer tasks per wave. All target
  the same absolute monotonic deadline 10 ms after all p producers report
  ready. Each producer spawns eight local tasks in its Hirsel unit or eight
  Tokio tasks or goroutines in the shared pool. Request cancellation of odd
  IDs, join all tasks and record the 1,024 even timers’ wake lateness
  relative to the deadline. The programmed wait is included in throughput.
  Tokio rounds timers to its clock tick. Go arms relative timers from
  `time.Until(deadline)`. No engine uses a virtual clock.
* **reply** sends 16,384 requests through three shared actors, each adding
  one, then back to the caller on hop four. The request queues hold four,
  the per-caller reply channel holds one, and each caller waits for the
  matching reply before sending again. The round trip includes queueing and
  reply handle transfer. This extends the single-server probe in
  `runtime/schedule` to a pipeline with every caller timed.

Data messages are two 64-bit words (ID and monotonic stamp). Requests carry
one 64-bit value and one native reply handle. Replies are 64 bits. Runtime
queue metadata and handle ownership costs differ. Hirsel and Tokio check
cancelled joins. Go closes a shared stop channel and waits for every goroutine
with a WaitGroup. A waiter taking a forbidden completion path fails the run.
Readiness marks the last step before a blocking operation. A task may observe
cancellation before its runtime parks it. No digest depends on park order.

All three preallocate latency arrays, take monotonic timestamps at the same
boundaries and store one integer per observation. The runner computes p50
and p99 from these arrays. The perf FIFO brackets the family including task
setup, joins and validation, excluding process startup and JSON output.
`cycles_per_message` divides user cycles by delivered messages, even timers
or round trips. Multiply `throughput` (messages/ns) by 1,000 for millions/s.

## Exact checks

Let k = p × n, where n is messages per producer or waves. The digest adds
1,000,003 per joined task (completed or cancelled) and 1,000,037 per
dropped offer to the observed sum. The following identities generate the
manifest constants.

| Family | Sum | Completed | Cancelled | Dropped |
|---|---:|---:|---:|---:|
| fanout | k(k+1)/2 | p | 0 | 0 |
| cancel | 10k² | 0 | 3k | k |
| timers | 8k(8k+1)/2 | 9k−a | a | 0 |
| reply | k(k+1)/2 + 3k | p+3 | 0 | 0 |

For cancel, the four accepted IDs in group j sum to 20j+10 for j from 0 to
k−1. For timers, a is the number of cancelled odd IDs. An odd timer can win
the race if the producer is preempted. Count its checked ID on wake or its
assigned ID on cancelled join, exactly once. Every even ID must fire. All
8k timers and k producers must settle, and a run with no cancellations fails.
The runner records a separately so missed cancellations remain visible.

Smoke runs each family at
p = 1,4,16,64 with 16 messages per producer or one wave and checks all 16
digests separately.
