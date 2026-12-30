# Simulation

[API overview](../API.md). [Operations and contracts](../sim.hirsel).

```hirsel
pub opaque type Seed: plain + key + send
pub fn value(seed: Seed) -> u64 nofail
pub fn run_until(c: Clock, deadline: u64, step: scoped fn(u64) -> () waits) waits
```

`Seed` is the deterministic simulation seed supplied by `hirsel sim` to a `@sim`
function. `value(seed)` returns its underlying `u64` for `std.sim.world.new`,
`plan`, `swarm`, and `std.prop.world_seed`.

`run_until(clock, deadline, step)` reads the clock before each call and passes
the current monotonic time to `step`. It returns when the clock reaches or
passes the absolute deadline. An already expired deadline runs zero steps.
The step may wait. It controls event processing and the time it spends inside
each call.
