# Calls between Places

Each caller keeps a single `places.Ref` and makes one synchronous `RunningOnly`
call at a time. The callee is a registered Runner `place_entry` with an in-memory
Store. It receives a one-element list of u64 and returns three times its element
plus the callee number. The caller checks by addition. The load driver also
checks the caller, sequence, destination, reply and total. A refusal, lost
reply, wrong result or unsuccessful slot exit fails the sample.

## What changes between arms

Both arms run the same checked image. In **pack**, all slots run in one
`pack-worker`. In **wire**, the callers run in a second worker process on the
same host. Each slot has its own Places and lifecycle sockets. The driver
uses the worker launch protocol from
[`packed_startup.c`](../../../../../runtime/hirsel-serving-linux/tests/packed_startup.c)
and the reference exchange from
[`packed.hirsel`](../../../../../runtime/hirsel-serving-linux/tests/packed.hirsel).
It acts as a fixed launcher for the known births and entries, confirms the
references, relays `HostPlaceCall` and returns the Runner's `PlaceCalled`.
The measurement excludes Catalog, placement decisions and the general
launcher's authority tables.

The same-pack arm also uses the wire. `core/core/places.hirsel` encodes
`call` through `call_io`. The compiler binds lifecycle operations in
`lower_place.hirsel` and lowers the reference operation in
`lower_designation.hirsel`. In `runtime/hirsel-direct-shells/adapters/place_call.hirsel`
a warm call sends opcode 23. `core/programs/platform/workload_launcher-places.hirsel`
chooses the accepted serving child and writes the lifecycle command.
`runtime/hirsel-serving-linux/packed.hirsel` passes the streams even to
colocated slots. Runner reads the command in `runner-host-wire.hirsel` and
dispatches it in `runner-place-relay.hirsel` and `runner-place-call.hirsel`.
`PublicOnly`, `SamePack` and `AnyHostLink` govern `places.wire` only. This
comparison estimates the effect of separating processes. It cannot isolate
the common framing, socket, scheduling or grant costs.

## Measurement

Every caller warms up for 128 checked calls and then makes 2,048 measured
calls. The driver starts the clock and inherited user instruction counter
at the common release barrier and samples both when the last caller finishes,
before retrieving the latency lists. The driver admits two calls per callee
at once, FIFO, in both arms. Callers include queueing in their elapsed times.
An unpaced 16-to-1 probe stopped at the first `Busy` (10). The grant mint
has one inbox slot. No calls are retried.

Rates use the complete interval. Percentiles use nearest ranks over all
caller samples. Instructions cover the driver and all pack workers. RSS sums
their resident sets at the end barrier, counting shared pages per process.
The guest's timed window excludes startup, authority confirmation and sample
export.

Use the [portable runner](../../README.md) with `--rows place-call` on x86-64
Linux with user instruction counting enabled. Two samples per engine cycle
through pack, wire, wire, pack. The warm-up takes place inside each sample.
For a direct replay, set `HIRSEL` to the absolute path of the shared kit's CLI
and run from the checkout root on a quiet box. On hybrid CPUs restrict the
whole run to the performance cores.

```bash
set -euo pipefail
w="$PWD/tools/perf/portable/workloads/place-call"
out=$(mktemp -d)
make -s -C "$out" -f "$w/Makefile" WORKLOAD="$w" HIRSEL="$HIRSEL"
worker="${HIRSEL%/*}/toolchain/libexec/hirsel/pack-worker"
run_matrix() {
    local row
    for row in "1 1" "4 1" "4 4" "16 1" "16 4"; do
        "$out/load" "$worker" "$1" $row "$out"
    done
}
for round in 1 2 3 4; do
    for arm in pack wire wire pack; do run_matrix "$arm"; done
done
run_matrix pack
run_matrix pack
```

The [ABBA receipt](../../../discovery/abba/place-call.json) keeps every sample.
One arm observation covers the five shapes in order. It sums wall nanoseconds
and retired instructions and takes the largest end-barrier RSS. Each metric
reports the median of eight observations per arm and the larger arm's
relative noise from `portable/judge.hirsel` (`noise`, in percent).
The last two same-pack sweeps are the wall-time negative control.

## Recorded run

The source baseline was `2310a56d591` on main. The shared kit was
`156903db9dc`. Between those revisions, call lowering, the direct-shell
adapter, pack worker, Runner relay and grant mint were unchanged. The edits
in `places.hirsel` concern publish refusals and the addition in
`packed.hirsel` queries pool memory. Neither runs here. Both arms use the
same compiled plan. Absolute counts belong to this kit since other compiler
and runtime code changed.

The selected eight-vCPU host was 99% idle over the second before the run.
All 1,511,424 timed answers including the controls matched, with zero
refusals. Splitting the packs changed median sweep wall time from 3.533 s
to 3.292 s and user instructions by −0.01%. Discovery marked the receipt
pending. Initial load was 0.39 (limit 0.25), wall-time noise was 6.64% and
the same-pack control drifted 16.93% (limit 2% each). The placement
difference is smaller than the control drift. Both arms pay the wire cost,
so these measurements cannot bound the savings from bypassing the wire.
