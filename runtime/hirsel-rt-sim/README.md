# Direct simulation

## Blocked tasks and virtual time

A simulated child schedules only tasks that can use a turn. The
[scheduler](bare/test_schedule.hirsel) shares the native rule in
[`sleeping`](../hirsel-direct-shells/kernel/wait.hirsel): a parked task is
eligible once its word is set, its deadline passes or it is cancelled.
On a provided clock, waits with strictly earlier deadlines still resume before
later ones, while waits tied at the same deadline (or withdrawn together) are
all eligible choices at that instant. When the root task (`0`) wakes from a
timed wait alongside ready non-watching queued tasks, it competes in
`test_choose_from` as the last eligible choice so the oldest-task guard every
32nd turn still favors queued tasks.
Draws, PCT priorities, change points, the oldest-task guard every 32nd turn
and the recorded `eligible` rows all index that filtered set in queue
order (followed by `0` when the root task competes). A blocked task keeps its
place in the queue.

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
[native child probe](tests/controls.c) via the runtime test driver (or
directly from the checkout root).

```sh
hirsel test runtime/hirsel-rt-sim --all --frozen --grant Tasks --rerun
"$runner/host" "$runner/driver" sim-controls "$out"
src=runtime/hirsel-rt-sim/tests/controls.c
aarch64-linux-gnu-gcc -std=c11 -O2 -Wall -Wextra -Werror "$src" "$linux_arm/runtime.a" -pthread -Wl,-z,noexecstack -o "$linux_arm/controls"
(cd "$linux_arm" && qemu-aarch64-static -L /usr/aarch64-linux-gnu ./controls)
```
