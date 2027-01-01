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

`task.settle_until(take h, until)` waits for the child. If it is already ready,
even at the deadline, the result is `Finished(outcome)`. On expiry the caller
requests cancellation, joins, and receives `Expired(outcome)`. Both carry the
child's actual `Result[R, JoinError]`, including a late success. Cleanup may
outlast the deadline. Either join can observe cancellation of the caller.
The helper is `noalloc` and requires `R: send + noalloc_drop`.
Use `task.join_until` to retain the handle on expiry.

`task.causes_text(causes)` renders a cause chain's primary cause as one line, for a
program that joins a failed or cancelled task and reports why. `Fail(m)` reads
`Fail: m`; `Capacity(c)` reads `Capacity: requested R, available A`, with `R` and
`A` the refused charge's `requested` and `available` in decimal; every other kind
reads its name: `Overflow`, `Bounds`, `Division`, `Unwrap`, `Cancelled`,
`OutOfTime`, `Stack`. Causes added during cleanup are not rendered.

## Joining and bounded fan-out

`task.value(take h)` joins a child and returns its value. If the child failed
or was cancelled, the caller raises the child's entire cause chain, including
the original sites and any cleanup failures. Use `task.join` when you need
to inspect the outcome yourself.

```hirsel signatures std/task
pub fn value[R: send](take h: Task[R]) -> R
pub fn map[X, R: send](
    width: u64,
    take inputs: List[X],
    start: scoped fn(take X) -> Task[R],
) -> List[R]
pub fn map_ranges[R: send](
    width: u64,
    n: u64,
    parts: u64,
    start: scoped fn(u64, u64) -> Task[R],
) -> List[R]
pub fn all[X, T: send, E: send](
    width: u64,
    take inputs: List[X],
    start: scoped fn(take X) -> Task[Result[T, E]],
) -> Result[List[T], E]
```

All three group operations call `start` in input order. It runs in the caller, so it can
borrow local state and choose the budget and placement for each child.
Only the values you pass to a spawn need to cross that spawn's boundary.
At most `width` children are registered at once. Any completion frees a slot
for the next input, even while the first child is still running.

- `map` returns every value in input order. Use it with a worker returning
  `Result[T, E]` to collect all successes and errors in that order.
- `map_ranges` works like `map` over the nonempty parts of `0 .. n`.
  It calls `start(lo, hi)` once per half-open range, waits for all the answers
  and returns them in ascending range order. For `count = min(n, parts)`,
  range `i` is `part_range(n, count, i)`. Zero `parts` raises `Fail`, even for
  empty input. Ranges are calculated as slots open, with no list of inputs.
- `all` returns `Ok(values)` in input order if every child succeeds. The first
  `Error(e)` observed in completion order stops further starts. The operation
  cancels the remaining children and waits for their cleanup under shield
  before returning `Error(e)`. Which error wins may depend on scheduling.
- Each operation cancels and drains its remaining children if a joined
  child fails or is cancelled, then raises that child's causes as `value` does.
  A failure in `start` also unwinds the set under shield.

Width zero raises `Fail`. With positive limits, empty inputs return `[]` or
`Ok([])` without calling `start` or creating a set. For `m` inputs or nonempty
ranges, the set has capacity `min(width, m)`. The output has `m` slots, as do
the ordering indices when the set holds more than one child.

```hirsel
fn square(take x: u64) -> u64 { x * x }

fn squares(tasks: Tasks, take xs: List[u64]) -> List[u64] {
    task.map(4, take xs, fn(take x) {
        task.spawn_unit(tasks, bytes 65536, x, square)
    })
}
```

`task.part_range(n, parts, i)` gives the half-open interval for part `i` of
`0 .. n`. The first `n % parts` intervals have one extra item. It raises
`Fail` for zero parts or an index outside `0 .. parts`.

### Choosing ranges for CPU work

For one chunk per available worker, pass `int.widen(task.parallelism(tasks))`
as both `width` and `parts`. For uneven work, choose more parts than workers.
For example, with `width = 2` and `parts = 8`, a free worker can start the next
range while another finishes a costly one. Keeping `parts` fixed preserves
range boundaries and the order of a subsequent fold as `width` changes.

Use `task.spawn_unit` to run CPU loops on multiple workers. Pass immutable
input with `shared.share`, give each child its own result and budget enough
bytes for that result and its scratch space. Keep the loop serial when
dispatch would cost more than the work. Width one still starts each child.
The caller can be cancelled at a wait. Children running long loops should call
`task.check_cancel()` between blocks so cancellation can finish promptly.
See the [shared byte scan](../../../docs/COOKBOOK.md#parallel-scans-of-shared-bytes).
