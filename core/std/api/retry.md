# Retry schedules, deadlines and budgets

[API overview](../API.md). [Types and operations](../retry.hirsel).

`std.retry` models bounded, multi-phase backoff schedules, monotonic deadline
enforcement, and retry-ratio token budgets. Step evaluation (`next`,
`wait_next`, `budget_deposit`, `budget_try_withdraw`, `doubling`) allocates
nothing (`noalloc`).

## Schedules and phases

Build a `Spec` from one or more sequential `Phase` entries and call `compile`
with the starting monotonic timestamp (`host.mono_ns(c)`). The initial attempt
counts toward `max_attempts`, so zero and one both yield no retries.

Each `Phase` pairs a `Curve` (`Fixed` or `Exponential`), a `Jitter`, and a
`max_steps` limit (`0` runs the phase until `max_attempts` or the deadline
stops retrying). When a phase finishes its `max_steps`, `State` advances to
the next phase and resets its window and previous wait to the new phase's
initial delay. Exhausting the final phase returns `Exhausted` even if
`max_attempts` is larger.

`compile` returns `EmptyPhases` when `phases` is empty, or
`InvalidMultiplier(mul_num, mul_den)` when any `Exponential` phase has a zero
denominator or a factor below one. `exponential_policy` constructs a
single-phase doubling `Spec`.

| Jitter | Wait in milliseconds, inclusive endpoints |
| --- | --- |
| None | Window |
| Full | Uniform from zero to the window |
| Equal | Uniform from half the window rounded down to the window |
| Decorrelated | Uniform from capped base to three times the previous wait, then capped |

`schedule` previews a bounded prefix from copies of `state` and `rng`,
advancing simulated time by each returned wait. `doubling` computes
`min(cap, base * 2^exponent)` directly in any fixed time unit.

## Deadlines and `Retry-After`

`next` takes the current monotonic `now_ns`, an optional server
`retry_after_ms` minimum wait floor, and an optional absolute `deadline_ns`.
The effective deadline is the earlier of `start_ns + max_elapsed_ms` (if set,
saturating at `u64::MAX`) and `deadline_ns`.

`retry_after_ms` floors the jittered wait without clamping down to the phase
cap. If `now_ns + wait_ms * 1_000_000 + min_attempt_ms * 1_000_000` would
exceed the effective deadline (or wake at the deadline with zero time left
when `min_attempt_ms == 0`), `next` returns `DeadlineExceeded` immediately and
leaves `state` untouched.

## Retry budgets and `wait_next`

`RetryBudget` is a Finagle/Tower-style rolling token bucket driven solely by
caller-supplied monotonic `now_ns`. `budget_new` validates `ttl_ms > 0`,
`ttl_ms` within the monotonic horizon, and `retry_ratio_bps <= 10000` (100%),
failing with `InvalidBudgetConfig` otherwise.

Call `budget_deposit` once per logical request and `budget_try_withdraw`
before each retry (or pass `Some(budget)` to `wait_next`). Deposits decay
across ten equal slices over `ttl_ms`, oldest deposits are spent first, and a
floor reserve refills at `min_retries_per_sec` up to `ttl_ms` worth of retries
so low-QPS traffic can still retry without letting old spikes fund later
storms.

`wait_next` reads `host.mono_ns(clock)`, evaluates `next` first, withdraws
from `budget` only if `next` succeeds (so `Exhausted` and `DeadlineExceeded`
never spend a token), and sleeps with `host.sleep_until`.

`RetryBudget` is passed as `mut`, so one task owns it. A client that serves
requests from several tasks keeps the `RetryBudget` in the task that owns the
connection pool and checks or deposits through its control channel:

```hirsel
// Pool-owner task holds `mut budget: std.retry.RetryBudget`.
// Worker tasks send `Deposit` on each logical request and `Withdraw(reply)`
// before retrying, keeping shared retry-storm accounting single-owner.
fn pool_retry_step(
    mut budget: std.retry.RetryBudget,
    c: Clock,
    is_deposit: bool,
) -> bool noalloc {
    let now = host.mono_ns(c)
    if is_deposit {
        std.retry.budget_deposit(mut budget, now)
        true
    } else {
        std.retry.budget_try_withdraw(mut budget, now)
    }
}
```

```hirsel
fn preview() -> Result[List[u64], std.retry.Error] {
    let spec = std.retry.Spec(
        phases: [
            std.retry.Phase(curve: Fixed(delay_ms: 10), jitter: None, max_steps: 2),
            std.retry.Phase(
                curve: Exponential(base_ms: 100, cap_ms: 500, mul_num: 2, mul_den: 1),
                jitter: Full,
                max_steps: 0,
            ),
        ],
        max_attempts: 6,
        max_elapsed_ms: Some(5000),
        min_attempt_ms: 200,
    )
    let state = std.retry.compile(spec, 0)?
    Ok(std.retry.schedule(state, std.rand.new(1, 2), 0, None, 5))
}
```
