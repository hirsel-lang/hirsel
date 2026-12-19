# Retry delays

[API overview](../API.md). [Types and operations](../retry.hirsel).

The caller performs each attempt and waits on its own clock. Call
`next_delay_ms` after failure. The initial attempt counts toward
`max_attempts`, so zero and one both yield no retries. Exhaustion is permanent.
`schedule` previews a bounded prefix from copies of the state and generator.

The first window is the smaller of base and cap. Each subsequent window
multiplies the last by the rational factor, rounds down to whole milliseconds
and clamps to the cap. The product is computed at full width. A zero denominator
or a factor below one returns `InvalidMultiplier(numerator, denominator)`.

| Jitter | Wait in milliseconds, inclusive endpoints |
| --- | --- |
| None | Window |
| Full | Uniform from zero to the window |
| Equal | Uniform from half the window rounded down to the window |
| Decorrelated | Uniform from capped base to three times the previous wait, then capped |

Decorrelated jitter starts with the capped base as the previous wait, saturates
the upper endpoint at the largest u64 and ignores the multiplier. An optional
Retry-After minimum applies after sampling and cannot exceed the cap. It affects
the next decorrelated draw but leaves the exponential window alone.
`doubling` gives a capped power-of-two delay directly in any fixed time unit.

```hirsel
fn preview() -> Result[List[u64], std.retry.Error] {
    let policy = std.retry.Policy(max_attempts: 4, base_delay_ms: 100, max_delay_ms: 500,
        multiplier_num: 2, multiplier_den: 1, jitter: Full)
    let state = std.retry.new(policy)?
    Ok(std.retry.schedule(state, std.rand.new(1, 2), 3))
}
```
