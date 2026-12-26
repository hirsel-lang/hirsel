# Selective reader discovery

Compare 4096 decisions on a prepared list with the same decisions on real
loopback TCP readers. The package is a standalone workspace using only
`std@1`. Every arm creates 4096 connections and admits the read halves with
credit. Only members in the zero-based range `[FIRST, FIRST + READY)` have
data. The other writers stay open and idle.

| Arm | Work timed per decision | State after a win |
| --- | --- | --- |
| `prepared` | `std.net.select_next` on keys built from registration order | Unchanged |
| `discovery` | Clear the scratch list, call `host.shared_hints`, then `std.net.select_next` | Unchanged |
| `read` | Discovery and selection, then cap validation, `host.shared_take_selected` and scheduler debit | One byte spent, the still-readable winner rejoins at the tail |

Equal ranks pick the first hint. Promoting the last ready member to rank
zero keeps that member winning even as it rearms. Both policies visit the
whole ready list in the current scheduler. The two non-consuming arms
have identical winners throughout. In the read arm equal ranks rotate in
FIFO order, giving each ready socket a turn. Compare the first two arms
to price discovery. Use the read arm's phase times for the changing queue.

## Replace scheduler registrations

Append `--churn 0`, `--churn 50` or `--churn 100` after `FIRST` and before
an optional `--perf`. Omitting the option keeps every initial ticket.
The scheduler first admits all members. At 50% it retires and immediately
replaces every second ticket, starting with the second. At 100% it
replaces them all. Each replacement keeps the logical ID, credit and rank.
Sockets join the shared receive set once in original ordinal order.
The ready range, FIFO sequence of logical IDs and payloads stay fixed.

The original keys are 1 through 4096. Replacement keys start at 4097,
in replacement order. The scheduler reuses the vacated slots, so every
replacement key exceeds the slot count and requires a host-key map lookup
in the selector with a direct slot check. Compare `selection_ns` across
churn levels. The read phase can also include host lookup by key.

## Run on a Linux measurement host

From the checkout root, set `RUN` to an absolute path for an empty output
directory and `CPU` to an allowed core. The build approves the manifest's
loopback listen and connect rules. Use a host with at least 16384 available
file descriptors.

```bash
set -euo pipefail
export HIRSEL="$HOME/.cache/hirsel/self-host/hirsel" HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" HIRSEL_MAX_JOBS=8
pkg=tools/perf/reader-discovery
"$HIRSEL" test "$pkg" --all --release --locked --test-timeout 300 -j 4 \
  --exact local/reader_discovery@1/main/ready_order_allowance_payload_and_retired_keys \
  --grant Net --grant Clock --grant Tasks
mkdir -p "$RUN"
(cd "$pkg" && "$HIRSEL" build . --release --locked -o "$RUN/readers" \
  --approve sha256:5405a017b62e6994ab027c632cb53bf7cb3c7bda0ea23d83fd7f06e7c10d3f27)
cd "$RUN"
ulimit -Sn 16384
for ready in 64 512 4096; do
  for rank in equal promoted; do
    for arm in prepared discovery read; do
      taskset -c "$CPU" ./readers "$arm" "$rank" "$ready" 0 >> raw.jsonl
    done
  done
done
for first in 0 1023 2047 3071 4095; do
  for arm in prepared discovery read; do
    taskset -c "$CPU" ./readers "$arm" equal 1 "$first" >> raw.jsonl
  done
done
for churn in 0 50 100; do
  for rank in equal promoted; do
    for arm in prepared read; do
      taskset -c "$CPU" ./readers "$arm" "$rank" 4096 0 --churn "$churn" >> churn.jsonl
    done
  done
done
```

The singleton sweep holds the ready fraction, decision and byte budget
fixed while moving the winner through registration order. A rise in
`read_ns` alone points to the host's lookup of the selected key. Inspect
`shared_read` and its reader lookup in the matching runtime. A rise in
`discovery_ns` with ready count instead points to refresh and hint copying.

## Counters and observations

To collect counters, create the two FIFOs once in the run directory and
replace each invocation above with the following command using its arm,
rank, ready count and first index. Use a fresh name for each counts file.

```bash
mkfifo perf.ctl perf.ack
perf stat -D -1 --control=fifo:perf.ctl,perf.ack --no-big-num -x ';' \
  -e cycles:u,instructions:u -o "$arm-$rank-$ready-$first.stat" -- \
  taskset -c "$CPU" ./readers "$arm" "$rank" "$ready" "$first" --perf >> raw.jsonl
```

Each JSON line records one invocation. `setup_ns` covers connections,
preloading, registration and replacement, initial readiness and allocation.
`trial.churn_percent` is the requested percentage. `displaced_members`
and `displaced_ready` count observed keys beyond the slot range across
all tickets and the ready subset. `ready_keys` records the initial host
snapshot, including its order. The initial
probes must make progress toward the exact registration-order snapshot.
`setup_hint_counts` retains their successive lengths. During measurement
there are no retries. `probes` counts calls to `host.shared_hints` and
`hints_returned` counts the returned keys. Neither counts kernel events.

The three timing arrays retain monotonic nanoseconds in decision order.
Unused phases have empty arrays. `ns_per_winner` is the integer sum of all
phase times divided by `winners`. Clocks include their own overhead. The
perf window spans the loop, including validation, sample storage and the
control handshake. Divide user cycles and instructions by `winners`.
Kernel time contributes to the wall samples only.

Every decision checks the entire expected order, exact generation-tagged
ticket, logical ID, host key, class and one-byte allowance. `winner_keys`
and `payload` preserve the observations. Reads must match the predicted
byte at that member's stream offset and the budget must balance. The
focused law also exercises idle sets and retired keys after logical ID
reuse. Failed checks abort before emitting a row.
