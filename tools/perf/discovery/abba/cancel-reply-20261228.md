# Cancellation and replies on four physical cores

Both [receipts](cancel-reply-20261228.json) are **pending**. The four cores and their siblings were idle at the precheck, but host load exceeded 0.25 throughout. Each row ran once with 32 peer–Hirsel–Hirsel–peer blocks interleaved with 32 all-Hirsel controls. Both controls passed the 2% limit. Discovery kept lead 4 pending.

| Row | Hirsel / peer ms | Ratio | Instructions M | Peak KiB | Control drift | Load range |
|---|---:|---:|---:|---:|---:|---:|
| cancel-p1 / Tokio | 10.96 / 4.20 | 2.61 | 62.37 / 20.67 | 3028 / 3256 | 1.62% | 14.72–15.46 |
| reply-p64 / Go | 15.69 / 11.32 | 1.39 | 120.96 / 73.21 | 3878 / 3948 | 0.19% | 15.46–15.51 |

The [unchanged workload](../../portable/workloads/fanin_contention/main.hirsel) at `9953ccc28e2` used the [same shared kit](runtime-20261228.md) `156903db9dc`, before apart accounting change `3f90756619e`. CPU mask 4,6,12,14 on an i9-13900. Each run checked the digest and settlement counts. Only the workload's FIFO window contributed user instructions. Peak RSS covers the process.

## Where the difference occurred

Separate Intel PT runs on those binaries give approximate wall ns and user instructions per cancelled task or completed reply, Hirsel first. The decoder sampled every 100th instruction across all threads. The windows include concurrent work. Trace timestamps advance in roughly 208 ns steps. In 564 of 1,024 Tokio waves, the first abort and join poll shared a timestamp. Treat the short intervals as estimates. The traced totals differ from the untraced medians above.

| Row and window | Wall ns | Instructions | Extra instructions |
|---|---:|---:|---:|
| Cancel · setup and spawn | 1,033 / 382 | 6,811 / 1,148 | 5,663 |
| Wait for offers and parks | 787 / 456 | 4,008 / 2,543 | 1,465 |
| Issue cancellation requests | 553 / 36 | 2,000 / 177 | 1,823 |
| Join and consume | 1,172 / 420 | 5,607 / 2,049 | 3,558 |
| Drain and close | 249 / 159 | 1,655 / 959 | 695 |
| Reply · through last caller launch | 28 / 6 | 22 / 9 | 13 |
| Requests through last answer | 1,128 / 653 | 7,346 / 4,403 | 2,943 |
| Remaining joins and collection | 8 / 3 | 16 / 1 | 15 |

**Cancellation.** All 1,024 waves reached the first ready receive, cancel, join and drain in order. The three children per wave wait on a full send, an empty receive and a timer. They announce readiness before blocking. [Spawn](../../../../runtime/hirsel-direct-shells/kernel/variants/unobserved/units.hirsel#L453) and [join](../../../../runtime/hirsel-direct-shells/kernel/variants/live/tasks.hirsel#L943) windows accounted for 70% of the 40.57 M excess instructions. Cancellation requests accounted for 14%. Counting just the requesting thread from entry to return of [hirsel_core_cancel](../../../../runtime/hirsel-direct-shells/kernel/variants/live/tasks.hirsel#L861) versus Tokio remote_abort gave about 832 / 150 instructions per call (97-instruction sampling, 3,072 matched calls each). Cleanup can run during join.

**Worker search.** In four precise user-cycle profiles, `worker_main` took 2,444 of 7,768 samples (31.5%). Of its samples, 2,199 (90%) fell in [bounded pre-park search](../../../../runtime/hirsel-direct-shells/kernel/variants/unobserved/units.hirsel#L304), including 1,959 around the pause and time check. The worker polls local and shared queues with a [25 µs search interval](../../../../runtime/hirsel-direct-shells/kernel/base/units.hirsel#L663). Across the pool the trace counted 42.21 search pauses per cancellation and about 4.57 M instructions in the search block. Dispatch calls [run_unit](../../../../runtime/hirsel-direct-shells/kernel/variants/unobserved/units.hirsel#L419) outside that loop.

**Replies.** The 64 callers completed 16,384 trips through three relays. Caller, first two relays together and final relay turns cost about 3,335 / 2,384 / 1,252 instructions and 777 / 272 / 152 ns per trip inside `run_unit` (97-instruction sampling, classified by workload call site). Those worker times can overlap. Median caller latency was 58.9 µs versus Go's 43.6 µs. The table reports elapsed time divided by trips.

One worker dispatched 41,660 of 41,757 turns. The [full send](../../../../runtime/hirsel-direct-shells/kernel/variants/unobserved/channel.hirsel#L239) and [waiting receive](../../../../runtime/hirsel-direct-shells/kernel/variants/unobserved/channel.hirsel#L91) paths called `park_conn` 20,841 and 20,847 times. Most lock calls came from [connection access](../../../../runtime/hirsel-direct-shells/kernel/base/channel.hirsel#L286) (41,690), [handoff insertion](../../../../runtime/hirsel-direct-shells/kernel/base/units.hirsel#L780) (41,626) and [removal](../../../../runtime/hirsel-direct-shells/kernel/base/units.hirsel#L1176) (41,613). Only 34 of 129,922 calls took the [slow path](../../../../runtime/hirsel-direct-shells/kernel/base/memory_locks.hirsel#L21). Repeated wait bookkeeping and handoffs dominate the lock traffic. The earlier guest's 36% combined share did not repeat here. In 5,331 precise cycle samples, `spin_lock` took 4.1%, [end_wait](../../../../runtime/hirsel-direct-shells/kernel/idle.hirsel#L205) 3.5% and [suspend_unit](../../../../runtime/hirsel-direct-shells/kernel/base/units.hirsel#L889) 2.5%.

| Hirsel events per unit | Wake claims | Task suspensions | Connection parks | Pool parks | Futex calls | Steals / attempts | Lock pauses |
|---|---:|---:|---:|---:|---:|---:|---:|
| Cancelled task | 1.813 | 1.815 | 1.049 | 0.924 | 2.291 | 1.505 / 3.675 | 1.384 |
| Round trip | 2.5445 | 2.5445 | 2.5444 | 0.00055 | 0.01349 | 0.00140 / 0.00195 | 0.00696 |

PT counts successful `claim_parked` transitions, `suspend_unit`, `park_conn`, `park_pool`, nonempty donor pops per `steal_unit` attempt and pause iterations in both lock loops. A park call can return without sleeping. A separate FIFO-window count of `sys_enter_futex` includes waits and wakes.
