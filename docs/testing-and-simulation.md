# Testing and simulation

Hirsel tests run under the same capability and budget rules as production binaries. Because no code can open a socket, touch disk, read wall time, or draw randomness without receiving a capability parameter, you can test real storage, networking, and crash-recovery paths deterministically inside `hirsel test`, and replay recorded production failures offline with `hirsel tape replay`.

## Unit and Place tests (`hirsel test`)

Mark any top-level function with `@test`. `hirsel test` runs each `@test` as its own isolated execution with its own grants and root byte limit (`PROG-4`). Returning `Ok(())` passes; returning `Error`, trapping, or hitting a run stop fails only that test.

```sh
hirsel test
hirsel test --locked --rerun -j 2
```

A pure `@test` (taking no capabilities and reaching no [`Foreign`](/docs/foreign/) code) is a function of its checked inputs and limits, so `hirsel test` can reuse a passing verdict across runs unless you pass `--rerun`. Test-only library dependencies live under `tests.dependencies` in `hirsel.hcfg` with their own `hirsel.test.lock`, keeping the production dependency closure clean.

To test a full Place (transactions, live query diffs, wire codecs, and relative deadlines), start it in-process with `runner.fixture.start`. The fixture runs `runner.operate` over the real wire path with typed calls, durable replies, `seen_at`, and relative bounds on the Place's clock. Call `runner.fixture.end` to stop and join the Place.

## Property testing (`std.prop`)

[`std.prop`](/docs/std/prop/) tests invariants over generated inputs (`search` for random sampling with shrinking; `all` for exhaustive bounded choice trees).

Every generator draws choices from an explicit `std.prop.Source` backed by a `std.rand.Pcg` seeded from the test's seed and case index, with no global RNG. The engine records each draw (`below`, `word`, `weighted`, `span`) on an internal choice tape and shrinks failing cases by editing that tape and re-running the generator. You never write per-type shrinkers. Replay a failure token with the same generator and bounds. A changed choice tree can invalidate a token.

## Built-in model checking (`std.model`)

[`std.model`](/docs/std/model/) runs a breadth-first state-space checker inside an ordinary `@test` function. Define a pure reducer `Model[S, A]` with:

- `init`: starting states;
- `actions(s, mut out)`: enabled transitions in stable order;
- `step(s, a) -> S`: deterministic state transition;
- `done(s) -> bool`: states allowed to have zero outgoing moves;
- `always`: two-state invariants checked on every edge `(prev, action, next)` (and initial states via `start`);
- `sometimes` and `sometimes_step`: reachability and transition-coverage laws that must fire on at least one real edge.

Pass explicit `Bounds { depth, states, step_steps, step_bytes }` so exploration stays finite. Once the reducer passes BFS, call `model.conforms` on traces recorded from your real implementation to check that every observed step matches a legal transition of the model.

## Law strength and anti-vacuity (`hirsel test --laws`)

A property test that rejects every input or a model check whose `Bounds` truncate before reaching interesting transitions can still return `Ok(())`. Running `hirsel test --laws` uses the recording runtime to observe every outermost `std.prop` and `std.model` call and prints a law verdict beside pass or fail:

| Verdict | Meaning |
| --- | --- |
| `sampled` | The sampled cases ran and passed |
| `held` | Exhaustive `std.prop.all` search finished within bounds |
| `closed` | Model exploration finished within bounds |
| `to depth` | Model check explored up to its depth/state cap without violation |
| `conforms` | Recorded implementation trace matched the `std.model` reducer |
| `truncated` | Search stopped early due to budget or case cap |
| `vacuous` | A property search checked no cases |

A closed model search fails if a required `sometimes` witness never fires. See the [law table](https://github.com/hirsel-lang/hirsel/blob/main/docs/laws.md) for the verdict ordering and tripwire reach reported by `hirsel test --laws`.

## Deterministic simulation (`std.sim`)

Because capabilities are plain parameters, swapping host `Dir`, `Net`, `Clock`, and `Random` for virtual implementations in [`std.sim`](/docs/std/sim/) runs the same production code under a seeded fault injector:

- `std.sim.world.new` creates a seeded world and a virtual clock. `std.sim.world.plan` creates a seeded fault plan.
- `std.sim.fs` mounts an in-memory disk image and injects seeded power cuts (`std.sim.fs.crash`), torn tails, and at-rest corruption.
- `std.sim.udp` and `std.sim.net` simulate packet loss, duplication, reordering, and network partitions across Hirsel's HTTP/2, DTLS, RTP, and QUIC suites.
- `s3.sim` and `local_bucket` emulate S3 conditional PUTs (`If-Match` and `If-None-Match`) so you can test `objects@1` Bucket Stores and Fleet moves without cloud credentials.

After mounting a simulated disk, use a helper like this to apply a seeded power cut and recover from the returned image.

```hirsel
// Unmounts the simulated disk and cuts power: only synced writes, and a
// seeded prefix of unsynced writes, survive.
fn power_cut(take d: Dir, take server: Task[std.sim.fs.Fs], seed: u64) -> std.sim.fs.Fs waits {
    drop(take d)
    let mut image = result.unwrap(task.join(take server))
    let mut plan = std.sim.world.plan(seed)
    std.sim.fs.crash(mut image, mut plan)
    take image
}
```

Re-running a failing test with the same seed on the same build repeats the disk cut, task interleaving, and failure site step for step **within a single unit**.

`--sim` determinism is currently **per-Unit**: tasks inside one unit share the seeded `std.sim` world and virtual clock, whereas cross-unit arrival order across `task.spawn_unit` is free until the simulated unit scheduler lands. A test that spawns multiple units must assert only what holds for every legal arrival order and count of inputs each unit can take at each point ([CONC-15](spec/tasks.md#conc-15-units)).

## Record and replay (`hirsel run --record`, `hirsel tape replay`)

When a bug happens against real host I/O instead of `std.sim`, record the run at the capability boundary and replay it offline with zero host grants:

```sh
hirsel run app --record run.hrt
hirsel tape replay app --tape run.hrt
hirsel tape replay app --tape run.hrt --diagnose
```

`hirsel run --record` links the optional recording runtime (ordinary builds link none of it and pay zero overhead) and logs every provider issue, delivery, and non-FIFO scheduler choice into `run.hrt`. `hirsel tape replay` feeds those recorded answers back into the program without opening a file or socket on your machine. `--diagnose` allows a changed build to consume the same tape and reports divergence, and `hirsel test --replay` checks determinism across your test suite automatically.

### Honest limits of recording and replay

Three boundaries keep tapes honest rather than silently approximate:

1. Native `Foreign` code is refused (`FFI-8`). Any program whose checked call graph reaches a native foreign function cannot be recorded or replayed (`hirsel tape replay` exits 2; `hirsel test --replay` fails that test). Wasmtime-contained `Foreign` modules (`FFI-10` to `FFI-16`) preserve determinism and remain recordable.
2. New runtime surfaces fail closed until settled. Some launch and runtime operations are unavailable under recording. See the [recording contract](/docs/recording/) for the supported operations and refusal rules.
3. Tapes are for debugging, not durability. A tape is never synced as a commit log and nothing resumes from it after a crash. Durable state and crash-safe side effects belong in [Place Store](/docs/place-store/) commits and triggers.

For the full tape format and operator capture rules, read [Recording and replay](/docs/recording/).
