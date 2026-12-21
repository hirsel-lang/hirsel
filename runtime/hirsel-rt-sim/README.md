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

## Child controls

The [child contract](../hirsel-rt-kernel/bare/test_hooks.hirsel) reserves
ordinal zero for baseline capture. Each positive ordinal runs in a fresh
child. Compare the hit flag and the exact prefix against the baseline. A
miss publishes the observed events with hit zero and exits 103.

Check the replay token against the test image digest before launching.
The token supplies its own seed. An unreachable turn or skew, or a choice
outside the ready set, exits 103 even with capture enabled. Compare the
resulting trace digest with the recording to verify the whole schedule.
A sparse token alone carries no digest of the original interleaving.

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
