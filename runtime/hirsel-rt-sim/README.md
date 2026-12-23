# Direct simulation

## Entry providers

Build the guest's arguments in a test wrapper with Tasks and the selected
seed. Omit host Dir, Net and Random from the launch requirements. Direct
rejects them before guest entry when simulation controls are set. Grant
construction happens earlier and can already open a host directory.

The [provider helpers](providers.hirsel) use independent seeded plans.
Keep the server tasks alive while the guest runs. Drop client handles and
join the servers at quiescence.

* `sim.start_udp(tasks, seed, std.sim.udp.defaults(), queue_bytes)` starts
  `std.sim.udp.start` on a fresh world and returns its Net, Clock and task.
* `sim.start_tcp(tasks, seed, clock, take network, queue_bytes, bytes server_bytes)`
  runs `std.sim.net.serve` on a separate `provide.net` port. Construct the
  network with `std.sim.net.new(std.sim.net.defaults())`. Apply grant
  restrictions to the returned Net before passing it to the guest.
* Use the UDP world's Clock for its clients. Without UDP, a wrapper can
  create a clock with `std.sim.world.new(seed, 0, 0)`. Drive that world
  when using timed operations. TCP and UDP each require their own Net.
  A wrapper needing both protocols on one Net needs a combined server.
* `sim.start_disk(tasks, seed, clock, queue_bytes, bytes server_bytes)`
  starts `std.sim.fs.serve` with an empty image and returns a Dir and task.
* `sim.guest_random(seed)` returns a seeded Random. Direct's entry Clock
  and telemetry stamps read the scheduler's virtual time. The launcher
  may attach an in-memory observer. Without one telemetry writes are discarded.

## Systematic schedules

`sim.explore(seed, config, build, delays, trials, run)` starts a fresh
traced world for each schedule. The callback recreates its inputs,
drives the world and returns `sim.Observation(output, cause)`. Include
the externally visible results in `output` and return a specific cause
for a failed invariant. Keep the provider and fault setup fixed.

At each turn the chooser exposes ready Units and FIFO lane heads, or
only overdue heads when the profile requires delivery. The previous
Unit is preferred when ready and eligible. Otherwise the first legal
move is preferred. Each remaining position in a simultaneous event
group is a separate choice, including timer and wall-clock ties.
A branch changes one choice after the last deviation and follows legal
defaults thereafter. The queue visits paths in increasing deviation order.

`Closed` means the finite tree ended. `Bound` leaves branches above the
declared deviation limit. `Cutoff` means the search did not finish.
`Failure(cause, token)` requires a fresh exact replay with matching
observations, legal choices, provider evidence, trace and complete script.
`Drift` withholds the token. Raw sparse replay follows explicit overrides,
so it alone cannot establish that a path obeys the profile.

`Campaign.counts` separates paths selected, worlds started, observations
completed, witness replays and their successes, and pending branches.
`search` keeps these for both this explorer and `hirsel test --explore`.

## Blocked tasks and virtual time

A simulated child schedules only tasks that can use a turn. The
[scheduler](bare/test_schedule.hirsel) shares the native rule in
[`sleeping`](../hirsel-direct-shells/kernel/wait.hirsel): a parked task is
eligible once its word is set, its deadline passes or it is cancelled.
Draws, PCT priorities, change points, the oldest-task guard every 32nd turn
and the recorded `eligible` rows all index that filtered set in queue
order. A blocked task keeps its place in the queue.

A task watching for a quiet run is eligible when activity changes. If only
such watchers remain, each gets one turn a round. When every task and the
dispatcher are blocked, virtual time moves to the earliest parked deadline.
Sleeps on the entry clock, channel waits and `task.next` all park this way.
With no deadline the run ends as `SimDeadlock`. Time does not pass a parked
deadline while outside work is pending.

The launcher's kernel has no wait words. Its waits poll, so
[every queued task](bare/polling.hirsel) is a choice there, and a sleep on
the entry clock moves time at once.

## Child controls

The [child contract](../hirsel-rt-kernel/bare/test_hooks.hirsel) reserves
ordinal zero for baseline capture. Each positive ordinal runs in a fresh
child. Compare the hit flag and the exact prefix against the baseline. A
miss publishes the observed events with hit zero and exits 103.

Check the replay token against the test image digest before launching.
The image links the scheduler, so a token from another scheduler has
another digest and is refused.
The token supplies its own seed. An unreachable turn or skew, or a choice
outside the ready set, exits 103 even with capture enabled. Compare the
resulting trace digest with the recording to verify the whole schedule.
A sparse token alone carries no digest of the original interleaving.

### Provider evidence

Recorded children publish `provider_evidence_digest` as `v1:` followed by
64 lowercase hexadecimal digits. Compare each candidate with its own replay
on the same image and settings. Require matching evidence, schedule,
participation, failure and required observations before offering a replay.
The `hsim1` token and `trace_digest` keep their existing schedule semantics.

The initial digest is SHA-256 of the UTF-8 bytes of `hirsel.sim-provider.v1`.
Each field replaces it with SHA-256 of the previous 32 bytes, a little-endian
64-bit tag and byte length, then SHA-256 of the field bytes. Format 36 uses
the task number, canonical issue and observed answer in order. Direct uses
logical task and provider creation numbers, operation arguments, input
fields and completed replies, including errors and delivered bytes. Only
the digest goes into the report. Recording does not retain payload copies.

### Virtual horizon

`HIRSEL_TEST_SIM_UNTIL_NS` accepts a decimal unsigned 64-bit elapsed time.
Omitting it leaves virtual time unbounded. The clock driver calls
`host_clock(ctx, 13, 0, next_common_elapsed_ns, 0, site)` before moving any
of its clocks. Scheduler skew and entry-clock sleeps check the same limit.
Work at the limit can finish. An advance past it stops the child with
status 103 before moving time. The capture reports `horizon_exceeded`,
`horizon_ns`, `next_timer_ns` (null for skew), participation and
`last_progress` at the last completed step. This is an incomplete run.
It cannot produce a verified replay or reusable pass.

The typed scheduler accepts `sim.set_horizon` before dispatch and returns
a terminal `HorizonExceeded` step. A blocked world without timers can
still deadlock. An always-runnable loop may never advance time, so step
and host limits remain independent.

## Verification

Run the package laws with only Tasks granted. Build Direct as described in
the [shell instructions](../hirsel-direct-shells/README.md), then run the
[native child probe](tests/controls.c) from the checkout root.

```sh
hirsel test runtime/hirsel-rt-sim --all --frozen --grant Tasks --rerun
src=runtime/hirsel-rt-sim/tests/controls.c
cc -std=c11 -O2 -Wall -Wextra -Werror "$src" "$out/runtime.a" -pthread -Wl,-z,noexecstack -o "$out/controls"
(cd "$out" && ./controls)
aarch64-linux-gnu-gcc -std=c11 -O2 -Wall -Wextra -Werror "$src" "$linux_arm/runtime.a" -pthread -Wl,-z,noexecstack -o "$linux_arm/controls"
(cd "$linux_arm" && qemu-aarch64-static -L /usr/aarch64-linux-gnu ./controls)
```
