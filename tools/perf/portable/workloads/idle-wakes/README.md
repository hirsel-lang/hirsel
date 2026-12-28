# Idle tasks and connections

At 100,000 idle TCP readers the hand-written record server used **512 MiB less RSS** than one task per connection. Grow-down stacks account for 391 MiB of the difference. The gap was 5 MiB at 1,000 and 51 MiB at 10,000. These are potential savings for this loopback server. A compiler transformation would have to preserve task semantics and might retain much of the non-stack cost.

The [ABBA receipt](../../../discovery/abba/idle-wakes.json) was **pending** in discovery. Each same-arm control exceeded 2% drift in wall time. At 100,000 connections that drift was 3.47% and load reached 1.33 against a 0.25 cutoff. There is no reliable latency crossover here. The result warrants checking memory on a service with tens of thousands of parked readers before investing in compiler changes.

## Measurements

A runs one task per item. B uses one task with explicit records. The figures are the means of the two runs of each arm, including the mean of their p99 values.

| Mode | N | Arm | RSS B/item | Stack B/item | ns/wake | User instructions/wake | p99 µs |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| tasks | 1000 | A | 6533.1 | 4116.48 | 1748 | 3893 | 112.8 |
| tasks | 1000 | B | 274.4 | 8.19 | 224 | 1878 | 2.8 |
| tasks | 10000 | A | 6076.8 | 4098.05 | 2161 | 3889 | 242.9 |
| tasks | 10000 | B | 95.4 | 0.82 | 198 | 1707 | 22.4 |
| tasks | 100000 | A | 6037.1 | 4096.20 | 1880 | 3887 | 1548.1 |
| tasks | 100000 | B | 68.4 | 0.08 | 147 | 1690 | 123.9 |
| tcp | 1000 | A | 6471.7 | 4104.19 | 14251 | 6520 | 134.6 |
| tcp | 1000 | B | 1077.2 | 2.05 | 13536 | 4278 | 106.3 |
| tcp | 10000 | A | 6010.1 | 4096.82 | 8292 | 6235 | 712.3 |
| tcp | 10000 | B | 639.0 | 0.41 | 10978 | 3914 | 817.0 |
| tcp | 100000 | A | 5962.1 | 4096.08 | 12982 | 6193 | 12056.1 |
| tcp | 100000 | B | 590.2 | 0.04 | 11492 | 3874 | 8990.9 |

## Work

`tasks` sends to one channel per task in A and one mailbox for an indexed array in B. Task 0 holds 64 extra non-tail calls across the wait and must return the sum 1 through 64 on join. `tcp` uses one reader per accepted socket in A. B registers the same read halves with `host.shared_receive` and keeps the write halves and state in an indexed array. The load driver uses 16 loopback source addresses with 6,250 explicit ports each at the top size. Every 256 accepts it waits for an acknowledgement to stay within the listener backlog.

Both modes use eight live u64 words per item. One round wakes a consecutive 1% of the population and waits for every answer. After 100 rounds each item has been touched once. The second pass checks that each item retained its update. Item i gets a one-byte challenge x = 1 + i mod 251. On pass p, starting at 1, the expected answer is 257i + 17(x mod 8) + px. The task driver checks each reply and rejects duplicate ids. The TCP client checks the eight-byte little-endian reply on the originating socket. The portable manifest also fixes the expected sums for 2N answers.

RSS is the change in the Hirsel process’s Linux `smaps` between the control connection and the idle barrier, divided by N. The barrier waits for all reader starts or record registrations. The stack column uses resident pages of grow-down mappings (`VmFlags: gd`), including any growth of the main stack. Kernel socket buffers, page tables and the external client are outside process RSS. Fixed code and allocator costs matter most at 1,000.

Elapsed time per answer is the whole 200-round exchange divided by 2N. Latency starts at each send and ends at receipt in the batch, including queueing. p99 is the nearest rank within a run. The driver counts user instructions on the Hirsel child across the wake window, including the channel driver in task mode and excluding the TCP client. Setup, sorting and teardown are outside the window. A missing or multiplexed counter, a timeout or a wrong reply fails the sample.

## Receipt

The 48 samples ran on 28 December 2026 in 75 seconds on an eight-vCPU Linux VM, with the server on CPU 2 and the client on CPU 4. The unit started at load 0.24. Each receipt records the highest one-minute load observed at either end of the wake window across its eight samples. All 3,552,000 replies passed.

The release build used shared kit `156903db9dcb` from main, older than the source checkout `fdd588b520e8`. The direct runtime’s stack allocation, scheduler, channels and TCP receive paths were unchanged between those commits. Both arms are modes of the same executable. Compiler changes since the kit could move the absolute timings.

The receipt contains all samples in execution order. Each group starts with ABBA. For each metric, compare the mean of the outer pair with the mean of the inner pair. Noise is the largest absolute percent deviation from the corresponding arm mean. Repeat with AAAA for the negative control and use the largest absolute percent change among the three pair means. The receipt gives RSS in bytes per item, wall in ns per wake and instructions per wake. Sample columns hold byte and nanosecond totals, including the unloaded RSS in `base` and incremental idle RSS in `rss`.

The driver digest is SHA-256 of the newline-terminated lowercase SHA-256 hex digests of `Makefile`, `load.c`, `workload.json`, `hirsel/hirsel.hdata`, `hirsel/main.hirsel` and `../../netload/net.h`, in that order.

## Repeat

Use the portable manifest on x86-64 Linux with two available CPUs, permission to count instructions on a child, and a hard file limit above 100,000. For the full comparison, choose two separate physical cores on a quiet machine. The following starts in the repository root with `HIRSEL` set to the kit executable and `SERVER` and `CLIENT` set to the chosen CPU numbers.

```sh
export WORKLOAD="$PWD/tools/perf/portable/workloads/idle-wakes" STORE="$PWD/core/vendor"
mkdir -p "$HOME/.cache/hirsel-scratch/idle-wakes/run"
cd "$HOME/.cache/hirsel-scratch/idle-wakes/run"
make -f "$WORKLOAD/Makefile" HIRSEL="$HIRSEL"
systemd-run --user --wait --pipe --collect --same-dir \
  -p MemoryMax=6G -p MemorySwapMax=0 -p RuntimeMaxSec=240 -p LimitNOFILE=262144 \
  taskset -c "$SERVER,$CLIENT" make -sf "$WORKLOAD/Makefile" \
  WORKLOAD="$WORKLOAD" CPU="$SERVER" abba
```

When the host tracks loopback flows, run the unit in its own network namespace with only loopback up. Otherwise recently closed connections can fill the host’s tracking table across samples. On the measurement VM we used `unshare --net` inside the unit and brought up `lo`, then ran the comparison as the ordinary user with just `CAP_PERFMON`. No shared kernel settings changed.

Each sample has a 90-second alarm. The harness raises its own file limit before starting the server. It exits only after checking the child’s exit status. To inspect the receipt, copy `tools/perf/discovery/abba/idle-wakes.json` into the discovery input root’s `abba/` directory and `tools/perf/discovery/hirsel-leads.jsonl` into `discovery-inputs/`, then run `tools/perf/discovery` on that root. Discovery computes qualification at read time, including the default 180-minute age limit.
