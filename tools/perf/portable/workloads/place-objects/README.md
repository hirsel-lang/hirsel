# Keyed Places

Use a Linux machine with cgroup v2, user systemd with delegation, bubblewrap,
GNU Make, Python 3, procps and a kit with host-run and platform_main.
From the repository root run

```sh
make -s -C tools/perf/portable/workloads/place-objects prepare
make -s -C tools/perf/portable/workloads/place-objects small
make -s -C tools/perf/portable/workloads/place-objects full
```

Preparation builds the recipes and the Hirsel driver, then deploys to an
isolated loopback host. Each row restarts that host in its own network and PID
namespace. Use the same absolute BUILD directory for setup and both rows.
The default is `~/.cache/hirsel-scratch/place-objects`. Use a new preparation
after changing the kit or App. The directory includes the local host state
and operator configuration. Keep it private and discard it after the run.

Each invocation uses new keys and leaves its Places published. Small publishes
31 Places and full publishes 1,019. A dry run and one measurement of both sizes
use 2,100 of the default 4,096 publications. Prepare a new deployment for each
independent comparison, even if the kit and App have stayed the same.

The Hub maps a key to a Place with its own process and Store. The driver
requests a route, opens a managed Wire session and checks the result of a
committed Store transaction. It keeps its own count, key-specific payload
digest and birth name. The keyed case measures two more updates on the open
session. A separate read checks the final count. Create and wake span the
Hub request through the first durable reply. At wake that reply must include
the old count and a digest over the stored bytes. The two payload sizes are
1 KiB and 1 MiB. The small and full rows use 24 and 1,000 keys of 1 KiB
respectively and another two keys of 1 MiB.

The crash-retry case kills the selected Place while its first write is in
flight, reconnects with the same request identity and checks the durable
answer table prevented a second mutation. The App keeps that table itself: a
session on a published origin does not take the Runner's recovered stream calls. The alarms case schedules durable
trigger entries, restarts the isolated host before they are due, and checks
the Store transition is stable across repeated reads. It reports the largest
observed lateness in milliseconds. Zero means every alarm fired in its due
millisecond. Burst-wake evicts a cohort and sends its first calls together.
Every answer is checked against the stored counter and payload digest.

All times are nanoseconds. The case totals split the caller's elapsed time
between obtaining the route, opening the session and completing the transaction.
The last interval includes Wire transfer and decoding. The driver reports
nearest-rank percentiles. Each case also has `wall_ns`, from its first planned
call to its last answer, so objects per second are `acknowledged` over it. A
failed row still prints its cases. A missing admission, incorrect answer or more than
1% incomplete or over five seconds in a case fails the row. The top-level
create and wake percentiles describe the 1 KiB case.

For contention the driver opens eight callers on small and 32 on full. Each object
allows one Wire session per full-row caller. Each client asks for credit for
one encoded request, including the local call header. The object constructs
the payload in its Store. Each caller sends eight writes. The first call
of each caller shares a scheduled start.
One pass targets the same key and another splits callers evenly over four other
keys. Replies must advance each caller's count in request order. The combined
answers for a key must be a permutation of the exact range of expected counts.
A fresh session reads each final value.
