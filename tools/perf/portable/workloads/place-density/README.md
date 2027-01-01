# Packed Place density

Run `bash hirsel-perf/run --rows place-density/small` or
`bash hirsel-perf/run --rows place-density/full`. Outside a bundle, from this folder,
point `KIT` at a complete release kit with its `revision` file. Use a quiet Linux
host with a user systemd manager, cgroup v2 delegation and free ports 17881 and
17882. The assembly worker is non-dumpable. Its own unit uses noninteractive
sudo for two reads after checking the PID's name and host cgroup. Only PSS,
anonymous PSS and the number of descriptors are returned. The fixture uses
disposable local credentials and no external clients.
Run one row at a time.

```bash
KIT=$(realpath "$HOME/.cache/hirsel/self-host")
WORK=$(mktemp -d "$HOME/.cache/place-density.XXXXXXXX")
mkdir "$WORK/setup" "$WORK/small" "$WORK/full"
bash -c "$(python3 -c 'import json; print(json.load(open("workload.json"))["setup"][0][2])')" bash "$WORK/setup" "$KIT" "$PWD"
(cd "$WORK/small" && "$WORK/setup/density" "$WORK/setup" "$KIT" small >result.json)
(cd "$WORK/full" && "$WORK/setup/density" "$WORK/setup" "$KIT" full >result.json)
```

Setup builds the driver and both recipes in release mode. A throwaway host
populates the assembly object cache. Each measurement starts its own host with
only those objects, an empty catalog and new Stores. The unit caps memory at
12 GiB, disables swap and allows 65,536 descriptors per process. Its driver and CLI sit outside the measured subtree.
The sampler reads every descendant, including the catalog, ingress, launcher,
Hub and any remaining assembly processes. `mem.jsonl` contains the process list
with PSS and open descriptor counts, cgroup memory and host state at each cut.
A process or group that ends between listing and reading counts as gone, with no
memory. Any other read error fails the row.
The separate 128 MiB run writes `pool-mem.jsonl` and `pool.json`.

The Hub and packed child adapt the actor-churn App. The child increments a
counter in one Store transaction per write and answers with its new value.
Each client checks the durable sequence for that key across sessions and checks
that the birth did not change. At 5, 10, 20 and 50 keys (full 10, 100, 500 and
1,000), all keys receive one write, two hot keys receive a further 2N each,
then all keys stop, wake and receive a further write. This makes 6N writes per
level, 510 or 9,660 total. Up to four clients start together in each closed-loop
batch. Each connection stays open until the next connection to that key takes
over or all clients disconnect. During long batches the driver sends
WebSocket Pong heartbeats to keep the other connections open. It spreads
them over half the WebSocket idle interval so they do not arrive in one
burst. The report counts these control frames separately as `transport_pongs`. The active
census includes one open Wire session per Place. The idle census follows
the last disconnect.
The first latency starts at batch dispatch. Send latency starts at the transaction
send after admission. The deadline is ten seconds. An open failure, missing or
incorrect answer, incomplete census or more than 1% late disqualifies the row.
The driver exits nonzero and withholds the fitted values on failure.

The driver reads every page of `hirsel ps --json`. A `Serving` child that
answered in this interval is active. The others are idle. Reawakened is a
subset of active whose first answer continued the counter after eviction.
A `Cold` child has no slot. After the last slot leaves, the host keeps the empty
worker for 1.5 s. The parked observation prices that shared process before it
exits. It cannot attribute any of those bytes to a particular former slot.
The host has no separate parked status for each packed slot. Here `parked` counts
the last cohort sharing the empty worker during that grace period. Each report
must agree with the worker census. Each serving slot needs at least one thread
besides the dispatcher. During cooling, `Starting` and `Failed` are separate
counts. The host can retry idle shutdown without a caller. The receipt includes
the largest number failed in any one cooling sample.
If the worker disappears between the paginated status report and the process
scan while cooling, the driver repeats both observations once. It accepts
that transition only when every Place is cold and the worker is gone.
The time to zero includes this confirmation.

Zero requires all children cold and the worker gone. Idle is configured to
1,750 ms for small and 7,500 ms for full. Elapsed time runs from the
last checked answer to the observation, sampled every 250 ms plus census time
around the idle deadline. The Hub is reported separately and included in residual
host cost. `time_to_zero_ns` is the final drain and `zero_ns` retains all drains.
`pss_bytes` covers the whole host at the largest active sample. State counts
are observed maxima, so they do not sum to the cohort size.

Each line fits total bytes or descriptors against actual cohort size with an
intercept. `rmse` is the root mean squared residual in the same units. The
worker's PSS counts once per pool. `host_pss` and `host_fds` cover all processes,
`cgroup` uses memory.current including cache, and `non_file` sums anon and kernel
from memory.stat. The per-GiB rate divides the largest active cohort by its
whole-host non-file charge. It is a normalization at the tested size. Check the
fixed cost before extrapolating. PSS apportions shared pages, including mapped
files. The cgroup charges pages to their owner and also counts kernel memory and
unmapped cache. Compare the sum of Pss_Anon with anon at the same cut.

The separate 128 MiB probes (`pool` for small calls and `pool-deep` for one
deep-stack call near the 7.5 MiB task stack limit) climb one correct write at a
time. Their clients and counters are kept in `pool.calls` / `pool_deep.calls`
separately from the fixed-size row. The first start without an answer in 10 s
ends the climb. Each probe then asks for eight more Places at once. Each must
wait as `Starting`, and the same worker must still serve every Place that was
open. The first may open late, when the pool's use has settled. `pool.places` is
the number it holds and `pool.held` its memory.current less active_file and
inactive_file. `pool.per_place` is what one more idle Place added to it. A probe
fails when that is more than `pool.beside`, which the host asks for beside
`n_place`; then raise `slot_memory` in
`runtime/hirsel-serving-linux/packed.hirsel`. Because an idle task stack keeps
the pages touched by a deep-stack call, `pool-deep` sets `slot_memory` (10 MiB).

The driver also supports standalone per-slot memory breakdown cases (measuring
`memory.current` less file cache across 32 additional Places, split into stacks,
runtime tables including `plan.size`, and kernel memory): `never-called`,
`idle-small`, `idle-deep` (~4 MiB stack), `idle-deep-7m` (~7 MiB stack), `busy`,
`stopped-woken`, `stopped-woken-same`, and `large-module` (run `prepare-large`
first to populate the object cache for `actor_large`).

`regions.txt` groups the largest active worker's mappings by backing, mode and
size. Its per-mapping PSS figures lose more precision to rounding than the
rollup used for the fits. The independent 4 GiB class supplies
the larger fit. A row reaching its planned size establishes a lower bound there.
