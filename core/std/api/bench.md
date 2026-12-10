# Bench

[API overview](../API.md). [Operations and contracts](../bench.hirsel).

`measure(clock, warmup, iterations, run)` reserves room for the samples before
running `warmup` untimed calls. It returns one elapsed monotonic nanosecond
reading per measured call, in call order. The clock comes from the caller.

`percentiles(take samples)` sorts the samples and returns `None` if they are
empty. The integer mean rounds down. Percentile p takes the element at
one-based rank ceil(count × p / 100). The summary includes the count, mean,
p50, p99 and maximum.

`report(label, stats)` returns one newline-terminated JSON object with the escaped
label, count and the four statistics. Duration field names end in `_ns`.
