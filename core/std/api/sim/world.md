# Simulation world

`std.sim.world.new` creates a virtual clock and a SplitMix64 decision stream.
Start `run` in a task that owns the world. At quiescence it advances the clock
to the earliest pending timer. It returns when quiescence finds no timer.
`step` makes one such advance and returns false when quiescence finds no
timer, for a driver that must also stop on its own signal.
`drive_until_cancelled` drives the clock in the background until its task is
cancelled. While the run is quiescent with no timer it stays parked, so a
sleep that starts after an idle gap still completes and a deadlocked run
stops with `Deadlock`.

`detach` transfers the world's plan, including its one-shot faults, to a
provider. A plan belongs to one task. Choices within one provider therefore
consume its own stream.

## Several clocks

```hirsel
pub opaque type Clocks: send
pub fn clocks(mut w: World) -> Clocks
pub fn drifting(mut c: Clocks, start_mono_ns: u64, start_wall_ms: u64, rate_ppm: i64) -> (u64, Clock)
pub fn step_at(mut c: Clocks, index: u64, at_ns: u64, by_ns: u64)
pub fn wall_step_at(mut c: Clocks, index: u64, at_ns: u64, delta_ms: i64)
pub fn pause_at(mut c: Clocks, index: u64, start_ns: u64, end_ns: u64)
pub fn reach(c: Clocks, index: u64, deadline: u64) -> Option[u64] noalloc
pub fn repro(c: Clocks, mut out: String)
pub fn driven(w: World) -> bool noalloc
pub fn drive(take c: Clocks, tasks: Tasks) waits
pub fn drive_observed(take c: Clocks, tasks: Tasks, turn: scoped fn() -> ()) waits
```

`reach` projects a monotonic deadline onto the base timeline. It returns the
first instant at or after the current base time when the selected clock reaches
the deadline, or `None` if that instant cannot be represented.

For nodes that disagree about time, `clocks` takes the world's clock hand as
clock 0. That clock reads the base timeline exactly. `drifting` adds a clock
whose monotonic reading at base instant `t` (nanoseconds since `clocks`) is
`start + t + t * rate_ppm / 1000000`, truncated toward the base reading. It
returns the clock's index. The rate lies strictly between -1000000 and
1000000, so every clock moves forward. `step_at` jumps a clock forward by
`by_ns` when the base timeline reaches `at_ns`, so its reading from then on
is `by_ns` higher.

Wall time stays at its start reading except for `wall_step_at`, which adds
`delta_ms` to it when the base timeline reaches `at_ns`. A negative delta is an
NTP step back. The monotonic and boot readings do not move, so elapsed-time
sleeps are unaffected, and a pause does not delay the step. Steps due together
apply in the order they were added, and each stops at 0.

`pause_at` freezes one clock's monotonic reading during `[start_ns, end_ns)`
on the driver's timeline. Monotonic time and its drift resume where they left
off. The boot reading keeps counting the elapsed time and drift during the
pause. A step due during a pause takes effect on both readings at resume.
Pauses on the same clock must be disjoint and nonempty. The driver's
timeline keeps advancing even when clock 0 pauses. `repro` appends the seed,
pauses and wall steps on one line to `out` before `drive` takes the clocks.

Start `drive` in its own task. It is then the only thing that advances any
of these clocks. Each round waits until every task waits. It finds the first
base instant at which some clock reaches its earliest pending timer or a
step of either kind falls due, and advances every clock in index order to its
reading at that instant. It returns after two rounds in a row find nothing to advance.
`drive_observed` calls the observer before every advance, so a law can count
quiescent turns without advancing the clocks itself.
After `clocks`, the world is driven: `run` and `step` fail on it, and
`driven` returns true. `sim.udp.serve` refuses a driven world; start the UDP
provider with [`sim.udp.start`](udp.md#driven-clocks) instead. A world
without `clocks` keeps the single-clock spelling above.

A test that takes an `Env` parameter can pass the seed from `test_seed` to
`new`. The [test command](../../../../docs/spec/cli.md#test-rounds-and-explanation)
selects seeds and reports each round separately.

## Scripted plans

```hirsel
pub type Script: send { tail: Option[u64], streams: List[List[u64]] }
pub fn script_gen(providers: u64, max_draws: u64) -> prop.Gen[Script]
pub fn plan_from(s: Script, provider: u64) -> Plan
pub fn word(mut p: Plan) -> u64 noalloc
```

Build a `Script` by hand or generate it with `script_gen`. Construct one plan
per provider at setup, using a stable zero-based provider ID. `plan_from`
copies the prefix at that index into the plan. An empty or missing prefix
starts directly at the tail. With `tail: Some(seed)` the tail starts at the
SplitMix64 finalizer of `seed ^ provider`, using the finalizer without its
state increment. The first tail draw increments that state by
`0x9e3779b97f4a7c15` before applying the finalizer. Consuming the prefix
leaves the tail state untouched. With `tail: None`, a quiet tail, every draw
past the prefix is the word 0.
`word` consumes one raw word from the same stream as `pick`. Use it for
replay protocols that specify their own mapping from words to choices.

`script_gen` scripts every prefix in full, up to `max_draws` words, and
gives a fresh case a quiet tail. Every draw a law makes within `max_draws`
is therefore a recorded word: shrinking lowers it toward 0 or removes it,
and a removed draw becomes 0. A law whose fault sites read index 0 as "no
fault" shrinks to the words of the draws its failure needs, and a failure
that needs none shrinks to empty prefixes. Size `max_draws` to the most
draws a provider makes.
The order in which providers run has no effect on their individual streams.

For a scripted plan and positive `n`, `pick` consumes one word `w` and returns
`floor(w * n / 2^64)`. This applies to the prefix and the tail. For fixed `n`,
lowering `w` can only lower or preserve the pick, and zero picks index zero.
Plans from `plan(seed)` and `detach` continue to use rejection sampling.

Each plan starts with no faults. Use `script(mut plan, site, fault)` to set a
one-shot fault for a provider's operation site. Draws leave the fault map
untouched. See [property tests with scripted plans](../prop.md#scripted-simulation).

`set_write_faults(mut plan, rates)` sets the chances of `Corrupt`,
`Misdirect` and `LostWrite` on a simulated filesystem. The three chances
are mutually exclusive and measured per 10,000 nonempty writes. Their sum
must be at most 10,000. With all three chances zero, writes consume no draws.
A one-shot fault takes precedence over the distribution at its site.

`set_rest_faults(mut plan, rates)` sets `RestFaults.rot`, the chance per
10,000 served filesystem requests that one durable file byte rots before the
request is served. It must be at most 10,000. `rest_fault(mut plan)` draws
it; with a zero chance it consumes no draws. `Rot` can also be scripted at a
site, where it rots once without a draw.

`set_space(mut plan, Some(limit))` limits the bytes that a simulated disk's
named files may hold together; plans start with no limit. A write past it stores
the part that fits and fails with ENOSPC (`Other(28)`) and that length, a whole
number of 4096-byte blocks on a `Direct` handle. `ZeroAt` past it fails and
stores nothing. Removing or truncating a file gives its bytes back. Creating a
file or directory takes no space. The limit draws nothing, so setting it leaves
the plan's other choices as they were. A `Script` holds draws only: like the
fault chances, the limit is the law's own setting, so report it with the seed.
`space(plan)` reads it back.

`set_latencies(mut plan, Latencies(read, write, flush))` sets the service
times `std.sim.fs.serve_scheduled` draws for reads, writes, and
`sync`/`sync_dir`; `latencies(plan)` reads them back, and plans start with
all zero. `latency(mut plan, Latency(min, mean))` draws one: `min` plus an
exponential delay of mean `mean` nanoseconds from one word, where word 0
gives `min` and a larger word a longer delay, so shrinking a script shortens
its delays. A zero `mean` returns `min` without a draw.

`quiet_disk_tail(mut plan)` makes `write_fault` and `rest_fault` use roll
9,999 once a zero-tailed prefix runs out. A distribution with a total rate
below 10,000 has a clean outcome at that roll. A rate distribution totaling
10,000 still faults. Explicit words, ordinary picks and seeded tails keep
their interpretation.

## Swarm faults and liveness

```hirsel
pub type SwarmProfile: send = SoakProfile | FaultProfile
pub type Swarm: send { seed: u64, profile: SwarmProfile, eio: u64, sync_unknown: u64, writes: WriteFaults, rest: RestFaults, writeback_error: u64 }
pub fn swarm(seed: u64, kinds: List[Fault]) -> Swarm noalloc
pub fn swarm_with_profile(seed: u64, kinds: List[Fault], profile: SwarmProfile) -> Swarm noalloc
pub fn swarm_on(s: Swarm, f: Fault) -> bool noalloc
pub fn show_swarm(s: Swarm, mut out: String)
pub fn swarm_plan(s: Swarm, seed: u64, sites: u64) -> Plan
pub type Liveness: send {
    budget: u64, steps: u64, at: u64, point: String, seen: set.Set[String]
}
pub fn liveness(budget: u64) -> Liveness
pub fn tick(mut l: Liveness) -> Result[(), String]
pub fn progress(mut l: Liveness, point: String)
```

A uniform fault rate hides bugs that need one fault kind on and another off.
`swarm` draws a `SoakProfile` (`soak`) fault mix as a pure function of its
seed, from `plan(seed)`: for each swarm kind in `Fault` order it picks on or off
(`pick(2) == 1` is on), then a level `k = pick(4)`. An enabled `Eio`,
`SyncUnknown` or `WritebackError` gets the chance `250 * (k + 1)` per 1,000
mounts; an enabled `Corrupt`, `Misdirect`, `LostWrite` or `Rot` gets the rate `2^k` per 10,000.
`swarm_with_profile(seed, kinds, FaultProfile)` draws a high-density `fault`
profile with the same band for those three one-shot kinds, write fault kinds
each drawn from `{0, 100, 500, 1000}` per 10,000 (sum at most 3,000 <= 10,000), and `Rot`
from `{0, 1000, 5000}` per 10,000. Kinds outside `kinds` stay off, but their
draws are still consumed, so each kind's setting depends only on the seed and
profile.
`swarm(seed, [])` turns every swarm fault off. `show_swarm` appends `swarm
<seed> profile=.. eio=.. sync_unknown=.. corrupt=.. misdirect=.. lost_write=..
rot=.. writeback_error=..` for a failure's repro line.

`swarm_plan(s, seed, sites)` returns `plan(seed)` with the swarm's write and
rest rates. With chance `eio`, then `sync_unknown`, then
`writeback_error`, per 1,000, it also scripts that one-shot fault at a site in
`[0, sites)`, drawing from a stream apart from the plan's own. A
`WritebackError` whose site is not a write does nothing. `sites` must be
positive when any of the chances is.

After the fault phase, a harness runs a fault-free convergence phase with a
step budget. `liveness(budget)` starts it, `tick` takes one step and
`progress` records each point the system moves forward to. Only the first
arrival at a point counts, so a stuck loop that repeats or cycles through its
points cannot renew its last progress. Once the budget
is spent, `tick` returns `liveness: not converged within <budget> fault-free
steps; last progress at step <n>: <point>`.

## Script campaigns

`campaign` accepts a seed-to-`Script` function and a law that consumes a
`ScriptRun`. It tries mutations derived from successful cases. When no mutation
is pending, it calls the seed-to-script function with the campaign seed plus
the case index, wrapping at `u64`. Each case uses the configured child step
and byte limits and derives its world seed from the campaign seed and case
index.

A law calls `pick_observed` on a scripted plan and returns the resulting
`Feedback` with its verdict. Supply stable provider IDs and operation site
numbers. If tasks deliver feedback independently, the law must order it
deterministically before it reaches the campaign. The campaign counts
distinct `(provider, site, outcome bucket)` features up to `max_features`.
The result reports whether that cap excluded a new feature. Each case records
at most `providers * max_draws` draws in total. The result counts every draw
that exceeded that recording limit, including draws in a failing case.
It keeps the first successful witness for a new draw location when the
observation adds a feature. It tries replacements at that provider's draw
slot, appending previously consumed words to the prefix when needed. For a
target index `i` at arity `n`, it finds the least word `w` satisfying
`floor(w * n / 2^64) >= i` using wide multiplication. A changed arity can
therefore change a word's outcome.

```hirsel
pub type CampaignOutcome = Falsified(ScriptCase) | Vacuous | Saturated | Sampled
pub type CampaignResult { cases: u64, features: u64, dropped_draws: u64, features_saturated: bool, outcome: CampaignOutcome }
```

`outcome` grades the evidence. A campaign that runs no case or observes no
feature is `Vacuous`. One that dropped a draw or excluded a new feature is
`Saturated`. Only `Sampled` is an unqualified pass.

`Falsified` holds the first failure's concrete `Script`, original case index,
and world seed. It takes precedence over the other outcomes. `script_tape(mut out, s, providers, max_draws)` appends the
words and continuations `script_gen` with the same provider count and prefix
limit reads to make the same first `max_draws` draws per provider as `s`,
reserving their whole length before the first write. A seeded tail's words
are materialized into each prefix up to `max_draws`, so shrinking from that
tape lowers and removes the draws the failing run made. Use that tape
with [fixed-input task shrinking](../prop.md#scripted-simulation) and retain
the campaign's simulation seed and failure index. The campaign explores only
draws the law observes. Fixed faults and scheduler choices remain part of
the law's own setup.

```hirsel
pub type DrawPoint: key + send { provider: u64, site: u64, slot: u64, arity: u64 }
pub type Observation: send { point: DrawPoint, word: u64, outcome: u64 }
pub fn new_feedback(max_draws: u64) -> Feedback
pub fn feedback_draws(f: Feedback) -> List[Observation]
pub fn feedback_dropped(f: Feedback) -> u64 noalloc
pub fn script_draw_index(s: Script, max_draws: u64, provider: u64, slot: u64) -> Option[u64] noalloc
```

Use `new_feedback` to collect `pick_observed` draws outside `campaign`,
`feedback_draws` and `feedback_dropped` to inspect the recorded `(provider,
site, slot, arity, word, outcome)` stream, and `script_draw_index` to map a
provider's slot onto its `script_gen` choice-tape draw index for resampled
causality reporting.

## Cross-Unit simulated world (`hirsel test --all --sim`)

Under `hirsel test --all --sim`, `set_skew(n, mode)` switches `SimCoordinator`'s
crossing-point clock skew profile (`SkewOff`, `SkewBounded`, or
`SkewAdversarial`) through a world-level simulated `Net` handle.
`set_clock_drift(n, clock_index, rate_ppm)`,
`set_clock_pause(n, clock_index, start_ns, end_ns)`, and
`set_clock_step(n, clock_index, at_ns, by_ns)` configure drift, disjoint freeze
intervals, and scheduled forward steps on `WorldSimClock` clock `clock_index`
(`0` is the primary entry clock), recording each mutation as a crossing point.
