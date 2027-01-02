# OpenMetrics registry and scrape

The [Hirsel metrics library](https://github.com/hirsel-lang/metrics/tree/af3a35ce6392bae4d6833ba020b8e9228f77990a)
and [client_rust 0.26.0](https://github.com/prometheus/client_rust/tree/5801bff0efa0b517f90c69e27b7aa1f118844894)
record the same observations and write both text formats. The Rust client
has encoders only. Its text tests call Python. The [parser adapter](parser)
uses [client_python 0.24.1](https://github.com/prometheus/client_python/tree/f417f6ea8f058165a1934e368fed245e91aafc14)
for both timed reads and independent checks.

## Reproduce

Select `--rows openmetrics_registry_scrape` in the portable runner.
The first setup needs network access to the pinned Git repositories and
Cargo's locked dependencies. Each checkout starts in its own empty directory.
To run the same preflight from this directory with a release kit, use

```bash
out=$(mktemp -d)
"$HIRSEL" build hirsel --frozen --package-store ../../../../../core/vendor \
    --target-cpu x86-64-v3 --grant Args --grant Tasks --grant Cores=8 \
    --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" check
```

The [Rust driver](peer.rs) generates the inputs from one SplitMix64 sequence
seeded with `0x4f4d4554`. [corpus.sha256](corpus.sha256) covers the 8,000,000
event bytes and four 1 MiB UTF-8 documents. Each little-endian event holds
a 16-bit series number and a 16-bit value. Each of 64 families has 32
distinct route and zone pairs. Counters add the value and gauges add the
value minus eight. Histograms use eleven inclusive HTTP latency bounds
plus positive infinity. Observations in units of 1/1024 second keep all
partial and final sums exact in binary64, even when thread order changes.

The first two documents use OpenMetrics 1.0 seconds, the other two
Prometheus 0.0.4 milliseconds. Each is at the library's 1 MiB limit.
They contain a classic histogram, gauges, escaped quotes, line feeds,
backslashes, UTF-8, infinities, NaNs and timestamps. The last label fills
the remaining bytes of each input without exceeding the line limit.

## Oracle

[OpenMetrics 1.0](https://github.com/prometheus/OpenMetrics/blob/e03cda261a73522b0201e1a06ff9dcf7d2c44bff/specification/OpenMetrics.md)
identifies a series by family and label set. Metadata and samples belonging
to a point can appear in different orders, and the histogram bounds must
increase. After parsing and validation, sort families by name, labels by
key and samples by name and labels. Keep the type, help, unit, every sample
and its timestamp. Compare values and histogram bounds by binary64 hexadecimal
value with a single spelling for NaN. Retain the OpenMetrics seconds and
nanoseconds separately and the Prometheus parser's seconds. Require the
OpenMetrics end marker. The fixed answers in [answers.txt](answers.txt)
come from `python3 -IB parser "$out" answers`, which only invokes peers.

For recording the adapter reads Rust's complete OpenMetrics output, requires
every expected name, label and bound exactly once and serializes each series
in event ID order. A scalar contributes one little-endian binary64 value,
a histogram twelve cumulative counts, its count and sum. Hirsel reads the
registry directly and checks the same keys before hashing this sequence.
For the held series and the scrapes the adapter canonicalizes the last text. For parsing it
compares Python's full results to the independently parsed re-exposition
of all four Hirsel results. The [laws](hirsel/laws.hirsel) also inspect
the typed readings, timestamp units and escape handling directly.

The [upstream cases](https://github.com/prometheus/OpenMetrics/tree/e03cda261a73522b0201e1a06ff9dcf7d2c44bff/tests/testdata/parsers)
supply four valid inputs, including `counter_exemplars`. OpenMetrics
[allows readers to discard exemplars](https://github.com/prometheus/OpenMetrics/blob/e03cda261a73522b0201e1a06ff9dcf7d2c44bff/specification/OpenMetrics.md#exemplars).
Hirsel checks the exemplar before dropping it. The adapter checks the
peer's exemplar labels, value and absence of an exemplar timestamp, then
removes only that field and compares the entire remaining sample, including
its own timestamp. Both parsers must reject nine inputs covering a bad
metric name, invalid label, reversed buckets, missing EOF, duplicate HELP
or TYPE, a missing exemplar body, a nonfinite exemplar timestamp and an
exemplar on a gauge.

## Measurement

Setup checks both engines on every row before enabling timing. Each sample
must reproduce its reference SHA-256 after the clock and acknowledged perf
window close. File I/O, generation, hashing, verification, process startup
and transport are outside the window. Both native builds use x86-64-v3.
The Rust release uses edition 2021, optimization level 3, fat LTO and one
code generation unit. Python uses the host interpreter in isolated mode.

Both drivers choose a family by its number and keep the handles that
registering returned. Neither passes the label text that the registry stored,
because both libraries copy a label set when they add it.

* `record-1`, `record-4` and `record-8` split two million events into equal
  contiguous batches. Workers prepare their labels and registries before
  release. Rust workers share a registry and call `Family::get_or_create`
  for each event. Each Hirsel unit owns a mutable registry and sees the
  same series space. Its time includes the snapshot and exact pointwise
  reduction after joining. These rows compare the cost of obtaining joined
  totals. They do not measure simultaneous writes to a shared Hirsel value.
* `record-held` finds all 2,048 series before the window and records the two
  million events through the handles it holds, `Series` in Hirsel and clones
  from `get_or_create_owned` in Rust.
* `record-scrape` records the events in 100 batches and writes the registry
  as OpenMetrics after each, so lookups run on a registry that has been read.
* `scrape-open` and `scrape-prom` write the full registry 100 times after the
  two million events. The first scrape puts the series in label order.
* `parse` materializes all four preloaded documents and retains the results
  through the end of the window.

## Measurement on 30 December 2026

The library [before](https://github.com/hirsel-lang/metrics/tree/609e8fb17a118467b4657fac925c26b63b7724be)
and [after](https://github.com/hirsel-lang/metrics/commit/af3a35ce6392bae4d6833ba020b8e9228f77990a)
its registry took handles, against `prometheus-client` 0.26.0. Hirsel kit
`f145e034f50c` (`8ba6ef6d`) and Rust 1.99.0 (`b940084d7`), both for
x86-64-v3. Each value is the median of five rounds. Within a round the three
binaries ran one after the other, and each round started with the next one.
`perf stat -D -1` counted user mode in the window at 100% coverage under
`setarch x86_64 -R`. Both machines were shared (one-minute load at the end 27 on 32
and 67 on 48 threads), so instructions and misses say more than time. The
older library has no held series. `parse` was not measured again, because the
parser did not change.

Intel Core i9-13900, P-core 3 and for four workers P-cores 0, 2, 8 and 10:

| Row | Engine | ms | Instructions (M) | Cycles (M) | Branch misses (M) | L1d misses (M) |
|---|---|---:|---:|---:|---:|---:|
| record-1 | Hirsel (`609e8fb`) | 206.10 | 1676.38 | 788.29 | 3.778 | 48.723 |
| record-1 | Hirsel (`af3a35c`) | 146.33 | 1390.78 | 543.49 | 2.349 | 26.984 |
| record-1 | Rust | 167.93 | 1699.47 | 639.97 | 2.935 | 25.344 |
| record-4 | Hirsel (`609e8fb`) | 119.28 | 1709.18 | 1197.45 | 3.967 | 50.034 |
| record-4 | Hirsel (`af3a35c`) | 66.83 | 1446.22 | 761.07 | 2.439 | 28.994 |
| record-4 | Rust | 111.97 | 1700.44 | 1336.42 | 3.049 | 24.842 |
| record-held | Hirsel (`af3a35c`) | 33.05 | 269.19 | 123.21 | 1.442 | 5.559 |
| record-held | Rust | 34.33 | 101.97 | 129.98 | 2.052 | 5.825 |
| record-scrape | Hirsel (`609e8fb`) | 491.51 | 4416.00 | 1832.37 | 10.830 | 108.253 |
| record-scrape | Hirsel (`af3a35c`) | 184.40 | 2200.82 | 695.68 | 2.567 | 27.059 |
| record-scrape | Rust | 284.84 | 2987.14 | 999.02 | 3.323 | 26.743 |
| scrape-open | Hirsel (`609e8fb`) | 88.57 | 975.14 | 301.00 | 0.209 | 1.601 |
| scrape-open | Hirsel (`af3a35c`) | 50.56 | 845.33 | 185.86 | 0.200 | 0.453 |
| scrape-open | Rust | 86.97 | 1290.62 | 316.31 | 0.358 | 1.195 |
| scrape-prom | Hirsel (`609e8fb`) | 56.13 | 966.47 | 202.06 | 0.189 | 1.481 |
| scrape-prom | Hirsel (`af3a35c`) | 45.83 | 836.93 | 161.22 | 0.195 | 0.380 |
| scrape-prom | Rust | 97.62 | 1433.90 | 350.98 | 0.281 | 1.262 |

AMD EPYC 7401P, core 6, for four workers cores 6, 18, 33 and 35, and for eight
cores 6, 9, 11, 18, 19, 20, 22 and 23:

| Row | Engine | ms | Instructions (M) | Cycles (M) | Branch misses (M) | L1d misses (M) |
|---|---|---:|---:|---:|---:|---:|
| record-1 | Hirsel (`609e8fb`) | 3054.08 | 1676.38 | 2228.82 | 5.573 | 82.341 |
| record-1 | Hirsel (`af3a35c`) | 1941.68 | 1390.78 | 1370.47 | 2.555 | 40.926 |
| record-1 | Rust | 2543.14 | 1699.31 | 1722.65 | 3.375 | 50.552 |
| record-4 | Hirsel (`609e8fb`) | 1771.67 | 1709.18 | 2205.05 | 5.575 | 78.147 |
| record-4 | Hirsel (`af3a35c`) | 908.22 | 1446.18 | 1157.95 | 2.623 | 41.510 |
| record-4 | Rust | 925.19 | 1699.71 | 1142.26 | 3.160 | 52.706 |
| record-8 | Hirsel (`609e8fb`) | 1111.34 | 1752.62 | 2922.26 | 5.810 | 80.058 |
| record-8 | Hirsel (`af3a35c`) | 484.66 | 1520.09 | 1432.35 | 2.784 | 42.752 |
| record-8 | Rust | 814.05 | 1699.85 | 2072.17 | 3.421 | 54.233 |
| record-held | Hirsel (`af3a35c`) | 214.04 | 269.20 | 229.05 | 1.465 | 11.697 |
| record-held | Rust | 154.15 | 101.97 | 164.55 | 2.120 | 8.578 |
| record-scrape | Hirsel (`609e8fb`) | 8200.68 | 4416.01 | 4829.83 | 13.451 | 144.693 |
| record-scrape | Hirsel (`af3a35c`) | 1741.60 | 2200.82 | 1854.86 | 3.386 | 43.720 |
| record-scrape | Rust | 3841.42 | 2993.50 | 2609.31 | 5.307 | 55.976 |
| scrape-open | Hirsel (`609e8fb`) | 1154.87 | 975.14 | 681.77 | 0.916 | 5.170 |
| scrape-open | Hirsel (`af3a35c`) | 797.67 | 845.33 | 512.37 | 0.812 | 2.521 |
| scrape-open | Rust | 1490.55 | 1295.89 | 891.90 | 1.617 | 4.056 |
| scrape-prom | Hirsel (`609e8fb`) | 763.28 | 966.48 | 659.12 | 1.023 | 5.145 |
| scrape-prom | Hirsel (`af3a35c`) | 675.20 | 836.93 | 508.93 | 0.913 | 2.500 |
| scrape-prom | Rust | 930.02 | 1439.13 | 950.17 | 1.634 | 4.344 |

Recording by labels takes fewer instructions than Rust on every row, and fewer
cycles except for `record-4` on the EPYC, where the two are level. The family
needs no search, and one hash and one comparison find the series, also after a
scrape. The older library compared with sorted points then, which is what made
`record-scrape` slow. Scrapes read label text that was rendered once, when the
series was added.

A held series takes 135 instructions per event in Hirsel and 51 in Rust for
the same work. The difference is list indexing through two pointers with a
bounds check each, and the work accounting on calls in generated code. The
Intel core hides it. The EPYC takes 1.4 times the cycles of Rust.

The earlier finding that equality of `List[(String, String)]` was dearer than
a loop over the pairs no longer holds. With this kit the two take 110 and 108
instructions per comparison of two equal pairs, and neither calls `list_at`.
