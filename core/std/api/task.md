# Task

[API overview](../API.md). [Operations and contracts](../task.hirsel).

A core spawn takes the worker last. Pass its inputs in parameter order after
the budget, as in `task.spawn(tasks, bytes 4096, take tx, take message, deliver)`.
Use `task.spawn(tasks, bytes 4096, start)` for a worker with no parameters.
A tuple supplied to a worker with one parameter stays one input.

`task.spawn`, `task.spawn_unit` and `task.spawn_unit_on` raise `Capacity` on refusal.
`task.try_spawn`, `task.try_spawn_unit` and `task.try_spawn_unit_on` return every input
on refusal. For two inputs match `Error((capacity, (take tx, take message)))`.
For a single input match `Error((capacity, take input))`, and for none match
`Error((capacity, ()))`. All unit operations require each input and the
result to be `cross`. For a dedicated helper, pass the cores before the budget.

`task.cancel_join` requests cancellation and consumes the handle to join the
child. A direct call takes the same steps and reaches the same turn points as
`task.cancel(mut h)` followed by `task.join(take h)`.
A child that already finished successfully returns `Ok(r)`. A child
that ends with `Cancelled` or `Failed` returns its full cause chain, including
any causes added during cleanup. The join is a cancellation point for the caller.

`task.causes_text(causes)` renders a cause chain's primary cause as one line, for a
program that joins a failed or cancelled task and reports why. `Fail(m)` reads
`Fail: m`; `Capacity(c)` reads `Capacity: requested R, available A`, with `R` and
`A` the refused charge's `requested` and `available` in decimal; every other kind
reads its name: `Overflow`, `Bounds`, `Division`, `Unwrap`, `Cancelled`,
`OutOfTime`, `Stack`. Causes added during cleanup are not rendered.

## Grouped starts and first success

`task.spawn_each(tasks, bytes n, take inputs, f)` reserves a handle list and tries
one local child per input, in order, each with its own `n` byte grant. It returns
`Ok(jobs)` or, at the first refusal, `Error((capacity, started, remaining))`.
The caller owns both the started handles and the unstarted inputs, starting
with the refused input. Earlier effects stand. Use a separate gate if work
must wait for all participants.

```hirsel
fn choose(tasks: Tasks, c: Clock, end: u64) -> u64 waits {
    let a = task.spawn(tasks, bytes 4096, 1u64, read)
    let b = task.spawn(tasks, bytes 4096, 2u64, read)
    let report = task.join_first_ok([take a, take b], At(c, end))
    result.unwrap(task.winner(take report))
}

fn read(take n: u64) -> Result[u64, u64] {
    if n == 1 { Error(n) } else { Ok(n) }
}
```

`task.join_first_ok(take jobs, until)` accepts local, helper and dedicated
handles returning `Result[T, E]`. Empty input raises `Bounds`. It reserves the
set and outcome storage before waiting, registers in input order and selects
the first joined application success. Its `Race[Result[T, E]]` has two fields.

- `decision` is `Won(i)` for the zero-based winning input, `Exhausted` after
  every child has lost, or `TimedOut` when the deadline wins.
- `outcomes[i]` owns that input's complete join result, including application
  errors, cancellation and all causes added by cleanup.

The decision is final before outstanding children are cancelled together and
drained. A late success stays in the report. The deadline bounds selection
only. Close any dependency requiring the caller before entering this operation.
A compute-only child can delay return or exhaust shared steps. Give it a bound
and explicit cancellation points. Caller cancellation at a wait aborts collection
and cleans up the remaining work.

`task.winner(take report)` moves the winner into `Ok(value)` and drops the other
outcomes. On exhaustion or timeout it returns `Error(report)` intact.

## Ordered fan-out

```
pub type Work[X] { budget: u64, input: X }
pub type FanError[E] = Spawn(u64, Capacity) | Join(u64, JoinError) | Sink(u64, E)
pub fn task.each_ordered[X: cross, R: cross, E](tasks: Tasks, width: u64, next: scoped fn() -> Option[Work[X]] waits, f: fn(take X) -> R waits, sink: scoped fn(take R) -> Result[(), E] waits) -> Result[u64, FanError[E]] waits
pub fn task.map_ordered[X: cross, R: cross](tasks: Tasks, width: u64, take work: List[Work[X]], f: fn(take X) -> R waits) -> Result[List[R], FanError[Never]] waits
pub fn task.part_range(n: u64, parts: u64, i: u64) -> (u64, u64)
```

`task.each_ordered` runs `f` on each item `next` yields, each in its own unit
(`task.try_spawn_unit` with the item's `budget` as `bytes n`), with at most `width` units
running at once, and hands each result to `sink` in the order `next` yielded the items.
It returns how many results `sink` took. `task.map_ordered` does the same over a list and
returns the results in the list's order. `task.part_range(n, parts, i)` is the `i`-th of
`parts` contiguous ranges covering `0 .. n`, for splitting rows or blocks among units.

- **Order.** Results reach `sink` in item order, whatever order the units finish in: the
  oldest unit is joined first. With the same inputs the sink sees the same sequence at every
  width, so a program's output does not depend on the width or the scheduler.
- **Bound.** `next` is called only while fewer than `width` units run, so at most `width`
  payloads, units and results are live. Each running unit holds its budget reserved from the
  caller's limit (CONC-3, MEM-19) until it is joined, so `width` times the largest budget
  must fit. `sink` runs in the caller while later items run. A `width` of 0 fails with `Fail`.
- **Errors.** The first refused spawn (`Spawn(i, c)`, the item's payload dropped), unit that
  ended `Failed` or `Cancelled` (`Join(i, e)`, with its cause chain) or sink error
  (`Sink(i, e)`) stops the fan-out. `i` is the item's index. Every unit still running is
  cancelled, then all are joined, before the error returns, and `next` is not called again.
  `map_ordered` has no sink, so its `FanError[Never]` is never `Sink`.
- **Ranges.** Each of `part_range`'s parts holds `n / parts` items, and the first
  `n % parts` hold one more. Consecutive parts tile `0 .. n`. It never overflows, even at
  `n` = u64 MAX. `parts` of 0 or `i >= parts` fails with `Fail`.
- **Authority.** `tasks` alone. **Charging.** A deque of at most `width` handles, plus each
  unit's reservation while it runs; `map_ordered` adds its result list.

```hirsel
type Strip: cross {
    first: u64,
    rows: u64
}

fn render(take s: Strip) -> Bytes {
    let mut out: Bytes = list.with_capacity(s.rows)
    for row in s.first .. s.first + s.rows {
        list.push(mut out, int.truncate(row % 251))
    }
    out
}

// Sixteen strips, four rendering at once, written in row order.
fn render_rows(tasks: Tasks, out: Stdout, rows: u64) -> Result[u64, task.FanError[WriteError]] waits {
    let mut part: u64 = 0
    task.each_ordered(
        tasks,
        4,
        fn() -> Option[task.Work[Strip]] waits {
            if part == 16 {
                return None
            }
            let (start, end) = task.part_range(rows, 16, part)
            part += 1
            Some(task.Work(budget: 65536 + end - start, input: Strip(first: start, rows: end - start)))
        },
        render,
        fn(take pixels: Bytes) -> Result[(), WriteError] waits {
            stdout.write_bytes(out, pixels)
        },
    )
}
```
