# Testing and simulation

Hirsel tests run under the same capability and budget rules as production binaries. Because no code can open a socket, touch disk, read wall time, or draw randomness without receiving a capability parameter, you can test real storage, networking, and crash-recovery paths deterministically inside `hirsel test`, and replay recorded production failures offline with `hirsel tape replay` on recording-capable runtimes.

## Unit and Place tests (`hirsel test`)

Mark any top-level function with `@test`. `hirsel test` runs each `@test` as its own isolated execution with its own grants and root byte limit (`PROG-4`). Returning `Ok(())` passes; returning `Error`, trapping, or hitting a run stop fails only that test.

```sh
hirsel test --all
hirsel test --all --locked --rerun -j 2
```

A pure `@test` (taking no capabilities and reaching no [`Foreign`](foreign.md) code) is a function of its checked inputs and limits, so `hirsel test` can reuse a passing verdict across runs unless you pass `--rerun`. Test-only library dependencies live under `tests.dependencies` in `hirsel.hdata` with their own `hirsel.test.lock`, keeping the production dependency closure clean.

To test a full Place (transactions, live query diffs, wire codecs, and relative deadlines), start it in-process with `runner.fixture.start`. The fixture runs `runner.operate` over the real wire path with typed calls, durable replies, `seen_at`, and relative bounds on the Place's clock. Call `runner.fixture.end` to stop and join the Place. The `tests.hirsel` that `hirsel new --place` generates follows this pattern. Its service test builds the Place from the same configuration, entries and request binding that `hirsel dev` serves.

## Property testing (`@rule`, `@prove`, `std.prop`)

Write a property as a function marked `@rule` or `@prove`. Its parameters are the inputs, and it holds by returning `true`, `()` or `Ok(())`. `hirsel test` runs it on generated inputs and reuses a pass as it does for a pure `@test`. `@prove` also promises a proof, checked with `hirsel prove [DIR] [--exact NAME | --filter TEXT] [--write OUT] [--json]`. [PROG-4](spec/programs.md) has the exact form.

```hirsel
@rule
fn reverse_involution(xs: List[u64]) -> bool {
    let mut ys = clone(xs)
    list.reverse(mut ys)
    list.reverse(mut ys)
    ys == xs
}

@prove
fn division_gives_back_its_input(a: u64, b: u64) -> bool {
    std.prop.given(b != 0)
    a / b * b + a % b == a
}
```

`std.prop.given(cond)` says when the rule applies. An input for which it is false does not count, and a failure never shrinks to one. Call it in the rule's own body, not in a function the rule calls. If more than 1,000 inputs are thrown away before 100 count, a `@rule` fails, and a `@prove` passes with a note: `no input tried`, or `only N inputs tried`.

A failure shows the smallest input found, by name: `names = 65, bit = 1`. Opaque types are built through their own validator, so a rule sees only valid values. `@rule(gen)` names a function that returns the `std.prop.Gen` to use instead of `std.prop.any`, and `@rule(gen, config)` also names a `std.prop.Config`, which can change those two numbers.

[`std.prop`](../core/std/api/prop.md) also has `check`, `search` and `all` (every input of a bounded choice tree), to call from a `@test`.

Every generator draws choices from an explicit `std.prop.Source` backed by a `std.rand.Pcg` seeded from the test's seed and case index, with no global RNG. The engine records each draw (`below`, `word`, `weighted`, `span`) on an internal choice tape and shrinks failing cases by editing that tape and re-running the generator. You never write per-type shrinkers. Replay a failure token with the same generator and bounds. A changed choice tree can invalidate a token.

## Built-in model checking (`std.model`)

[`std.model`](../core/std/api/model.md) runs a breadth-first state-space checker inside an ordinary `@test` function. Define a pure reducer `Model[S, A]` with:

- `init`: starting states;
- `actions(s, mut out)`: enabled transitions in stable order;
- `step(s, a) -> S`: deterministic state transition;
- `done(s) -> bool`: states allowed to have zero outgoing moves;
- `always`: two-state invariants checked on every edge `(prev, action, next)` (and initial states via `start`);
- `sometimes` and `sometimes_step`: reachability and transition-coverage laws that must fire on at least one real edge.

Pass explicit `Bounds { depth, states, step_steps, step_bytes }` so exploration stays finite. Use `std.model.explore(m, b, Counts)` to count hits or `std.model.explore(m, b, Examples)` to keep each goal's shortest path too. For a path in `stats.examples[i]`, `std.model.witness_actions(m, b, i, path)` recovers the actions and verifies the last edge. Once the reducer passes BFS, call `model.conforms` on traces recorded from your real implementation to check that every observed step matches a legal transition of the model.

## Law strength and anti-vacuity (`hirsel test --all --laws`)

A property test that rejects every input or a model check whose `Bounds` truncate before reaching interesting transitions can still return `Ok(())`. Running `hirsel test --all --laws` observes every outermost `std.prop` and `std.model` call and prints a law verdict beside pass or fail:

| Verdict | Meaning |
| --- | --- |
| `sampled` | The sampled cases ran and passed |
| `held` | Exhaustive `std.prop.all` search finished within bounds |
| `closed` | Model exploration finished within bounds |
| `to depth` | Model check explored up to its depth/state cap without violation |
| `conforms` | Recorded implementation trace matched the `std.model` reducer |
| `truncated` | Search stopped early due to budget or case cap |
| `vacuous` | A property search checked no cases |
| `gave up` | Property search rejected too many generated inputs |
| `unbounded` | Exhaustive search hit an unbounded generator path |
| `falsified` / `failed` / `diverged` / `incomplete` | Property counterexample, model violation, trace divergence, or incomplete conformance |

A closed model search fails if a required `sometimes` witness never fires. See the [law table](laws.md) for the exact per-family verdict ordering and tripwire reach reported by `hirsel test --all --laws`.

## Deterministic simulation (`hirsel sim`, `hirsel test --all --sim`, `std.sim`)

Because capabilities are plain parameters, swapping host `Dir`, `Net`, `Clock`, `Random`, and `Telemetry` for virtual implementations runs the same production code under a deterministic, seeded fault injector across both single-Unit and multi-Unit programs.

Mark simulation entries with `@sim` and run them with the top-level `hirsel sim` command (defaulting to 16 seeds, `pct3` scheduling strategy, bounded clock skew, and `--sim-fail-on-starvation`), or run any `@test` under the simulator with `hirsel test --all --sim`:

```sh
hirsel sim
hirsel sim --all --seeds 64
```

### Cross-Unit DST (`hirsel test --all --sim`)

Running `hirsel test --all --sim` links the test-only `sim-world` runtime (production builds link none of it and pay zero overhead) and runs the entire test — including every Unit spawned via `task.spawn_unit` — cooperatively on **one simulated worker (`w = 1`)** owned by `SimCoordinator`:

- **Crossing-point scheduling:** `SimCoordinator` intercepts every cross-Unit boundary (`spawn_unit`, `join`/`try_join`/`cancel`/`end`, `conn` send/receive/drop, `Shared` last-release refunds, `Posted` publish/read/next/release, world-provider ops, and deterministic `StepSlice` preemption) and holds cross-Unit arrivals in per-lane FIFO queues (`InFlightArrivals`), systematically exploring arrival visibility lag while preserving per-connection FIFO ([CONC-15](spec/tasks.md#conc-15-units), [CONC-17](spec/tasks.md#conc-17-connections)).
- **Wait sets.** `wait_set_repeats_two_unit_input_order` opens two helper gates in the order chosen by the simulator. Each helper sends to its own inbox and completes in its own task set. The consumer checks the four keys and payloads, repeats with the same seed and replays the arrival trace.
- **Completion order.** The runtime simulation law `completion_orders` uses two `HelperEnd` lanes, two choices of first delivery and a cancellation branch. It opens the corresponding child gates and checks each take and removal against the remaining ids, including reuse of a retired slot. This bounds the model to two live members and three registrations.
- **Entry parameters:** Under `--sim`, an entry `Clock` reads virtual time and an entry `Telemetry` is stamped with it. A test may also take `Tasks`, `Env`, `Stdout`, `Stderr` and a `places.Seed`, which holds the key and body its `TestRun` declares. Entry `Dir`, `Net`, `Random` and every other grant are refused, because the host would answer them. Build those inside the test with `provide.dir`, `provide.net` and a seeded `Random`.
- **Whole-world virtual time & seeded clock skew:** Virtual time (`T_world`) advances only when no task can run across all Units, timers, and in-flight network/UDP/FS events. When multiple tasks — including the root task — wait for the same instant on either the entry `Clock` or a `provide.clock`, every task whose wait ends at that instant is an eligible scheduler choice there (strictly earlier deadlines on a provided clock still resume before later ones). Multi-Unit runs also inject monotonic crossing-point jitter and rare preemption stalls (`SkewMode`), preserving causal monotonicity across shared clocks while exposing non-quiescent deadline races.

```sh
hirsel test --all --sim --seeds 64
hirsel test --all --sim --explore --seed 8 --max-delays 2
hirsel test --all --sim --seed 42 --sim-strategy pct3 --sim-skew bounded
hirsel test --all --sim --sim-replay hsim1:<build_digest_short>:<root_seed_hex>:<skew_mode>:<overrides>
```

Key `--sim` flags:

| Flag | Purpose |
| --- | --- |
| `--sim` | Run under single-worker `SimCoordinator` with a virtual entry `Clock` and `HIRSEL_TEST_SIM_SEED` |
| `--seed S`, `--seeds N`, `--seed-base K` | Select an exact root seed or sweep `N` seeds starting at `K` (default `0`) |
| `--sim-strategy pct\|pct2\|pct3\|pct4\|uniform\|adversarial` | Override the seed's swarm-selected cross-Unit scheduling strategy (`PCT-d`, uniform, or adversarial arrival delay) |
| `--explore` | Explore one fixed simulation seed per test, starting on the default schedule. Local deterministic tests only |
| `--max-delays N` | With `--explore`, cover through N deviations from the legal default (default 2). Zero follows just the default path |
| `--max-schedules N` | With `--explore`, run at most N schedules per test (default 2000, minimum 1). Replay checks are separate |
| `--sim-skew off\|bounded\|adversarial` | Override the crossing-point clock skew mode |
| `--sim-minimize` / `--no-sim-minimize` | Search up to five seconds for a shorter schedule and skew script after a failure (default on). Disabling reduction still verifies a script before publishing it |
| `--sim-fail-on-starvation` | Fail a closed simulation if a ready Unit or task never ran. A run that returned success ran them all |
| `--sim-until DURATION` | Stop each run once common virtual time would pass `DURATION` (`5s`, `500ms`, `100us`, `1000ns`). A cut run reports `incomplete`, never a pass, and is never cached |
| `--sim-replay TOKEN` | Run an `hsim1:...` script using its embedded seed and skew mode. The script replaces the strategy. Keep the other test settings. Incompatible with `--sim-skew`, `--sim-strategy` and `--sim-minimize` |
| `--allow-build-drift` | With `--sim-replay`, permit replaying a token from a different build digest for diagnostics |
| `--allow-host-grants` | Admit real host dependencies for a diagnostic run. Incompatible with replay |

### Exploring small schedules

Use `--sim --explore` with an ordinary test and a single seed (default 0).
Keep the scenario, provider inputs, fault plan and skew policy fixed. Use
`--seeds` and `--sim-strategy` separately for random campaigns. Host grants,
script replay and minimization cannot be combined with exploration.

Each test starts in a fresh child for each path. The runner follows the
ready queue by default. A task blocked on a wait is not a choice until its
word is set, its deadline passes or it is cancelled. When several tasks —
including the root task (`0`) on a timed wait — become ready at the same
instant on the entry `Clock` or a `provide.clock`, every one of them is an
eligible choice at that instant, while strictly earlier deadlines on a
provided clock still run before later ones. The runner records the
eligible task identities in queue order at each choice (with `0` after
queued peers when the root task competes), including the
oldest runnable task forced every 32nd turn. A replayed prefix must see
exactly those identities again. The
[in-process simulator](../runtime/hirsel-rt-sim/README.md) also offers
typed Unit, lane and event choices. Both use the same search. It finishes
all schedules at a lower deviation count before visiting the next count.
A different legal selection costs one, regardless of its position. A
forced decision costs zero even if a replay must encode it.

The JSON row's `sim.exploration` reports the seed, skew, bounds and these
counts. The text report shows the same ones.

| Field | Counts |
| --- | --- |
| `selected` | Paths chosen, including the default first one. One more than `schedules` when the last choice never launched |
| `schedules` | Search runs started. Witness replays are not included |
| `completed` | Search runs whose whole path was read back and matched the chosen prefix |
| `replays` | Witness replays run |
| `replays_verified` | Witness replays that repeated the failure exactly |
| `deviations` | Deviations in the last search run started |
| `pending` | Branches no run has taken. Each can contain many schedules, so this is not a schedule count |

The trace and provider digests describe the last search run. Exploration
bypasses pass caching.

After verifying a failure, the runner tries the default choice at its last
deviation. It keeps all earlier choices and the exact clock skews. A
passing neighbor must see the same ordered eligible tasks through that
dispatch, then pass again with the same observations and provider and
trace digests. The suffix follows the default policy in both runs. The
original failure and its replay command stand even if this check fails.

For a reproducible failure, `sim.exploration.passing_runs` counts these
extra executions (at most two), separately from the search bound and
failure replay. `sim.exploration.passing` is null if no neighbor could be
verified. Otherwise it gives the zero-based dispatch `step`, the scheduler's
ordered `eligible` task IDs, both selected indices and task IDs, and the
verified pass's digests and token. Run the row's `sim_pass_replay` command
to repeat the pass or `sim_replay` to repeat the failure. This isolates a
decision in the simulation. It does not measure native timing.

| Outcome | Meaning |
| --- | --- |
| `closed` | Every path in the finite choice tree for this scenario finished successfully |
| `bound_completed` | All paths within the requested deviation bound passed. Further alternatives remain |
| `incomplete` | The search stopped early. No pass or witness is issued |
| `reproducible_failure` | The first failing deviation level has a verified `hsim1` witness. Run the printed `sim_replay` command |
| `replay_drift` | Choice identities, script consumption, observations, digests or failure cause disagreed. No witness is issued |

An `incomplete` search leaves its test incomplete when a limit, a cancellation
or an outside wait stopped it. If the last run failed, the test counts as
failed with that run's own cause, and `sim.withheld_reason` says why it has no
witness. Partial observations, such as clipped output or a missing record, are
a failure too.

### Fail-closed `--sim` boundaries

Three fail-closed guards keep `--sim` runs honest and reproducible:

1. **`SimForeign`:** Any `@test` whose checked reach includes native `Foreign` code (`FFI-8`) is refused under `--sim`. Wasm `Foreign` modules (`FFI-10` to `FFI-16`) preserve determinism and remain admitted.
2. **`SimHostGrant`** refuses real dependencies such as a host Net, Dir, Random or Exec by default. With `--allow-host-grants`, the report names the host parameters in `host_grants` and marks the observed result `host-nondeterministic`. A failed assertion stays a failure. The seed can vary the schedule but cannot reproduce a host response. Mixed runs bypass deterministic pass caching, automatic reduction and token generation. They cannot use `--sim-fail-on-starvation`.
3. **`SimDeadlock`** requires live parked Units and no simulated events or possible outside wake. A host socket or another outstanding external operation can still wake the run. In that case the runtime returns `SimOutsideWait` (exit 102) and the runner reports `incomplete` with no token.

### Stdlib simulation control plane (`std.sim`)

[`std.sim`](../core/std/api/sim.md) drives both multi-Unit `WorldSim*` capabilities (under `hirsel test --all --sim`) and single-Unit `provide.*` in-memory mocks:

- **`std.sim.net` & `std.sim.udp`:** `cut`, `restore`, `connect_as`, `black_hole`, `abort`, `restore_at`, `udp.link`, and `udp.restore` dispatch directly to `WorldSimNet`/`WorldSimUdp` when `n: Net` is a world-level simulated handle (recording each mutation as a crossing point) and continue to control `provide.net` server tasks identically in single-Unit tests. `std.sim.net.configure` and `std.sim.net.set_allowances` adjust `WorldSimNet` latency/buffer physics and simulated host socket allowances.
- **`std.sim.fs`:** `crash_dir`, `power_cut_dir`, `rot_dir`, `torn_writes_dir`, `name_changes_dir`, and `receipts_dir` inject crash cuts, durable-only power cuts that tear pending durable writes, and bit rot directly on a `WorldSimFs` `Dir` capability across Units. Single-Unit tests can also mount an explicit `std.sim.fs.Fs` image with `provide.dir` / `std.sim.fs.mount` and call `std.sim.fs.crash` / `power_cut`.
- **`std.sim.world`:** `set_skew`, `set_clock_drift`, `set_clock_pause`, and `set_clock_step` configure `SimCoordinator` skew and `WorldSimClock` drift/pauses/steps under `--sim`; `new`, `clocks`, `drifting`, `pause_at`, `step_at`, `drive`, `plan`, and `swarm` continue to support custom virtual clock trees and seeded fault plans.
- **`s3.sim` and `local_bucket`:** emulate S3 conditional PUTs (`If-Match` and `If-None-Match`) so you can test `objects@1` Bucket Stores and Fleet moves without cloud credentials.

After mounting a single-Unit `std.sim.fs` disk, use a helper like this to apply a seeded power cut and recover from the returned image.

```hirsel
// Unmounts the simulated disk and cuts power: only synced writes, and a
// seeded prefix of unsynced writes, survive.
fn power_cut(take d: Dir, take server: Task[std.sim.fs.Fs], seed: u64) -> std.sim.fs.Fs {
    drop(take d)
    let mut image = result.unwrap(task.join(take server))
    let mut plan = std.sim.world.plan(seed)
    std.sim.fs.crash(mut image, mut plan)
    take image
}
```

### Example: saving while the disk is full

The [`save_draft` package](https://github.com/hirsel-lang/hirsel/blob/main/core/programs/save_draft)
tests an editor that saves with [`std.file.replace`](../core/std/api/file.md). The test gives the
editor a `provide.dir` that forwards each call to a mounted `std.sim.fs` disk and refuses
the step the test selects. It reads the disk underneath directly, as a separate reader
would, and checks that:

- while the disk stays full, saves of B and then C each write a real two-byte prefix,
  return `NotReplaced(Other(28))` and leave readers seeing A;
- the editor keeps C pending, and once space returns, one save writes C without the user
  entering it again, and C survives a crash;
- a refused file sync leaves A for readers and after a crash;
- a refused directory sync returns `Unsynced`, readers see B at once, and crashing two
  copies of the same image drops the rename in one and keeps it in the other.
- a refused rename whose temp-file removal is also refused returns `NotReplaced` with the
  stranded temp file named in the failure's `cleanup`, and that file is still on disk.

The disk never fills. The adapter scripts the refusals at known operations, so the test
says nothing about quotas or real capacity. Run it from the package directory:

```sh
hirsel test --all --rerun
```

### Reading a simulation failure

Every simulated row carries `sim.trace_digest` and, separately, `sim.provider_evidence_digest` (`v1:` plus 64 hex digits), which binds the provider replies the run observed. A `--sim-replay` run executes twice and counts as verified (`sim.replay: "verified"`) only when both runs publish the same record; a changed evidence digest fails it as `replay_diverged`. A `--sim-until` cut reports `sim.outcome: "horizon_exceeded"` with the horizon, the next timer (null for clock skew), the last progress before the cut and the Units and tasks left unrun. A missing, truncated or inconsistent capture fails the run closed.

For a closed deterministic run, the original seed, build and simulation settings are authoritative. Start with the JSON `repro` command on the build identified by `sim.build_digest_short`. The original trace is identified by `sim.original_trace_digest`.

The runner runs the exact encoded candidate twice on the same executable before offering `sim_replay`. Both runs must publish one record, and must match the seeded run in seed, skew mode, exit, failure site and detail, standard output, and the Units and tasks that ran. The strategy is not compared, because a script replaces it. A verified script is a debugging aid. Matching symptoms can have different causes. Put application-specific requirements in the test, for example by checking that a helper processed the request before testing its reply. Dispatch alone cannot prove that the request was handled.

`sim.token` is that script and `sim.minimized` says whether it was reduced. The rest of the `sim` record then describes the scripted run. `sim.original_trace_digest` and `sim.original_preemptions` keep the seed's own schedule. A token names the executable it was recorded on. The command for a test that ran beside others therefore adds `--allow-build-drift`.

`sim.ran_units` and `sim.ran_tasks` list what ran. `sim.unrun_units` and `sim.unrun_tasks` list what became ready but never ran. Task IDs are pairs of Unit ID and local task ID. A changed set, a passing replay, an incomplete capture, a different failure, a scripted run that cannot start or a token over 131,048 bytes (the most one argument can carry) withholds the token, and `sim.withheld_reason` says which. Starvation already present in the original run must survive reduction. The optional starvation check changes the test verdict without changing scheduling or imposing fairness. A successful run has nothing left to report, because a parent waits for its children ([CONC-8](spec/tasks.md)). Only a run that was cut or failed can starve.

## Record and replay (`hirsel run --record`, `hirsel tape replay`)

On Linux x86-64, `hirsel run PACKAGE --record PATH` records a qualified
standalone program to a new tape and retains its image. `hirsel tape replay PATH`
runs that image on the recorded observations with no program grants, and exits 0
when the run matches. The program must use the scoped runtime and take only
`Clock`, `Tasks`, `Stdout` and `Cores=N` grants. Other grants, Secret bindings and foreign
code are refused. `hirsel test PACKAGE --all --replay` records and replays each
selected scoped test under the same limits, and `hirsel test PACKAGE --all --exact NAME
--record PATH` keeps the tape of one. `hirsel tape replay PATH --outputs DIR` also writes what
the program printed to `DIR/stdout`. See
[Recording builds](recording.md#recording-builds) for the supported operations and
exact refusals.

### Keep a recorded failure as a regression test

A tape belongs to the image that recorded it, so it cannot test the next build. Keep the
failure instead. Shorten it to a small property case and check that case on every build.
The [`lease_tape` package](https://github.com/hirsel-lang/hirsel/blob/main/core/programs/lease_tape)
does this for a worker that completes a job after its lease went to another worker. It
runs Runner's lease queue on a Store in memory.

1. **Capture.** For a program that recording supports, `hirsel run PACKAGE --record PATH`
   keeps the failing run and `hirsel tape replay PATH` repeats it. Treat the tape as if it
   held credentials and keep it out of the repository. In `lease_tape`, two workers share a
   queue that ignores the lease number, and `hirsel run core/programs/lease_tape` exits 3
   when the answers break the specification. With `--record PATH` the same run leaves a tape.
2. **Turn the run into a case.** The task that owns the queue notes each request in the
   order it served it. That order is the schedule and the requests are the inputs, so one
   generated value holds both.
3. **Shorten.** `std.prop.shrink_tasks_from` starts from the choices that generate the
   case. Its law accepts only this failure: the first answer that `std.sim.lincheck` cannot
   explain completes a job under a replaced lease. Another failure, or a run that proves
   nothing, is not a smaller version of it.
4. **Pin.** The test compares the shortened token with a constant worked out by hand: take,
   expire, take, finish.

The pinned case runs on the real queue, which must refuse the late completion. It also runs
on the queue without the check and on the specification without the check, which must both
fail at the same request. The specification is written from the lease rules and shares no
code with Runner. The broken queue exists only in the test's adapter.

A recording is finite, so it can show a wrong answer but never that an answer will
eventually come. Check progress on a model with
[`leads_to`](../core/std/api/model.md#liveness).

`--sim-replay` takes a simulation token and `--laws` observes law outcomes.
Neither records host I/O.

The contract for [recording-capable runtimes](recording.md#recording-capable-runtimes)
is broader. There, a root that reaches native foreign code still cannot be
recorded, and spawned helpers that reach native code are opaque during
replay ([FFI-8](spec/foreign.md#ffi-8-a-program-that-reaches-foreign-code-is-never-recorded-replayed-or-reused)).
Keep durable state and crash-safe side effects in [Place Store](place-store.md).
