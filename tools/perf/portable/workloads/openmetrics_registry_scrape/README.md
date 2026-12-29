# OpenMetrics registry and scrape

The [Hirsel metrics library](https://github.com/hirsel-lang/metrics/tree/609e8fb17a118467b4657fac925c26b63b7724be)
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
"$HIRSEL" build hirsel --release --frozen --package-store vendor \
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

For updates the adapter reads Rust's complete OpenMetrics output, requires
every expected name, label and bound exactly once and serializes each series
in event ID order. A scalar contributes one little-endian binary64 value,
a histogram twelve cumulative counts, its count and sum. Hirsel reads the
registry directly and checks the same keys before hashing this sequence.
For encoding the adapter canonicalizes the actual texts. For parsing it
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

* `update-1`, `update-4` and `update-8` split two million events into equal
  contiguous batches. Workers prepare their labels and registries before
  release. Rust workers share a registry and call `Family::get_or_create`
  for each event. Each Hirsel unit owns a mutable registry and sees the
  same series space. Its time includes the snapshot and exact pointwise
  reduction after joining. These rows compare the cost of obtaining joined
  totals. They do not measure simultaneous writes to a shared Hirsel value.
* `encode-open` and `encode-prom` each write one full registry after the
  two million events, including the first read of cumulative buckets.
* `parse` materializes all four preloaded documents and retains the results
  through the end of the window.

## Smoke on 29 December 2026

### Before the lookup change

With [metrics 1bead7a](https://github.com/hirsel-lang/metrics/tree/1bead7a71735a25b2242ecaf57eaa8df79b269cf)
on an AMD EPYC 7401P, the two releases took turns with one warm-up pair
and five measured pairs per row. The starting engine alternated. The CPU
mask used the first 1, 4 or 8 entries of `44,28,24,2,32,21,36,39` on
distinct physical cores. The cores were 90–100% idle at selection. The
machine was shared, with one-minute load from 39.07 to 43.52. This run
does not establish the mine's idle-host, drift or freshness requirements.
All measurements are smoke. The shared kit
`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1` predates `c987ede2e92` and
`34ce586d276`. Rust was 1.99.0 and Python 3.14.4. FIFO-controlled
`perf stat -D -1` with `setarch x86_64 -R` reported 100% counter coverage.

| Row | Engine | Median ms | Median instructions | Median cycles | Range ms |
|---|---|---:|---:|---:|---:|
| encode-open | hirsel | 6.421 | 15,449,602 | 14,286,594 | 5.544–8.636 |
| encode-open | rust | 5.238 | 12,972,091 | 10,091,907 | 4.651–6.792 |
| encode-prom | hirsel | 7.857 | 15,340,234 | 16,485,425 | 6.395–14.890 |
| encode-prom | rust | 5.826 | 14,404,704 | 10,945,409 | 4.166–8.653 |
| parse | hirsel | 188.185 | 572,286,615 | 339,446,703 | 154.595–231.436 |
| parse | python | 3082.029 | 9,000,354,507 | 7,598,990,294 | 2857.605–3382.286 |
| update-1 | hirsel | 2192.103 | 5,899,700,506 | 5,187,869,106 | 1743.891–2360.502 |
| update-1 | rust | 497.716 | 1,651,404,467 | 1,195,171,794 | 407.796–761.903 |
| update-4 | hirsel | 878.045 | 5,955,104,793 | 6,291,567,464 | 584.819–1442.527 |
| update-4 | rust | 397.870 | 1,652,228,161 | 2,646,881,920 | 248.843–623.340 |
| update-8 | hirsel | 599.650 | 6,028,782,107 | 6,449,971,173 | 524.059–1139.480 |
| update-8 | rust | 388.255 | 1,652,782,433 | 3,684,364,439 | 278.195–466.354 |

On the one-worker run, `hirsel prof exec` attributed 118 of 225 cycle samples
to [series lookup](https://github.com/hirsel-lang/metrics/blob/1bead7a71735a25b2242ecaf57eaa8df79b269cf/registry.hirsel#L415).
The recent-series map keys are lists of string pairs. Its indirect probe
and string hashing were the two largest self costs. The Rust update profile
also spent 33.4% of its instruction samples in the string hasher.

### Registry lookup

[The change](https://github.com/hirsel-lang/metrics/commit/3c9e2885fe09f2350b0e6f05cd498151a63c3149)
reuses the parser's XXH3 label hash to find a candidate point among
unsorted series. A hit still requires equality of the complete labels.
A different key with the same hash goes in a full-key map. Both maps
contribute to the number of pending points and are cleared at scrape.
A law forces three unequal keys into one hash in each of two batches.
Removing the equality check leaves one point where the law requires three.
The change leaves label validation, parsing limits and synchronization intact.

In three alternating pairs on one core, the original and modified builds
produced identical totals. Median instructions for two million updates fell
from 5,899,700,715 to 4,642,096,112 (21.3%). Median cycles were 5,890,782,007
and 3,431,215,300. The elapsed medians were 2,408.057 and 1,376.831 ms.
The host was shared. Neither these timings nor the shorter encoding profiles
establish a cause for any encoding gap.

### After pinning metrics 3c9e288

The same host, kit, peer revisions and alternating protocol gave the
following smoke results on the first 1, 4 or 8 cores of
`32,10,7,24,3,19,9,46`. They were 83–99% idle at selection. One-minute
load was 37.38 at the start and 38.66 at the end. Every counter ran for
the entire window. Setup and all timed outputs matched the same reference
answers. The instruction reduction held at every width. One-worker wall
time rose between runs, so these results cannot establish a speedup.

| Row | Engine | Median ms | Median instructions | Median cycles | Range ms |
|---|---|---:|---:|---:|---:|
| encode-open | hirsel | 5.228 | 13,835,907 | 10,790,710 | 3.096–8.543 |
| encode-open | rust | 5.734 | 12,972,282 | 10,885,753 | 4.514–5.852 |
| encode-prom | hirsel | 5.880 | 13,726,645 | 12,768,341 | 4.173–8.607 |
| encode-prom | rust | 4.714 | 14,404,453 | 9,613,656 | 3.685–13.971 |
| parse | hirsel | 154.116 | 572,286,612 | 287,505,186 | 132.036–266.255 |
| parse | python | 3294.527 | 9,001,668,884 | 7,942,838,946 | 2595.452–3458.306 |
| update-1 | hirsel | 2582.889 | 4,642,096,987 | 5,279,933,677 | 1887.164–3526.203 |
| update-1 | rust | 638.385 | 1,651,415,522 | 1,561,282,569 | 582.152–706.104 |
| update-4 | hirsel | 846.964 | 4,676,949,762 | 5,857,967,849 | 531.928–1189.506 |
| update-4 | rust | 315.607 | 1,652,361,147 | 2,137,826,416 | 271.111–700.735 |
| update-8 | hirsel | 566.712 | 4,723,155,325 | 6,305,539,766 | 392.158–791.609 |
| update-8 | rust | 305.753 | 1,652,764,510 | 3,658,581,916 | 259.459–367.725 |

The new `hirsel prof exec ./hirsel --out update.hprof -- update-1 check`
capture still placed 61 of 140 cycle samples in
[series lookup](https://github.com/hirsel-lang/metrics/blob/3c9e2885fe09f2350b0e6f05cd498151a63c3149/registry.hirsel#L426),
including 39 in the recent-series lookup. Looking up the family by name
accounted for another 32 samples at
[registry.hirsel:260](https://github.com/hirsel-lang/metrics/blob/3c9e2885fe09f2350b0e6f05cd498151a63c3149/registry.hirsel#L260).
These costs remain even with one worker. This profile gives no evidence
of a runtime lock bottleneck.

A single Prometheus scrape yielded too few samples for attribution.
For profiling only, both drivers encoded 64 times inside the same FIFO
window, each time into a new string. The first call included the snapshot.
The last output on both sides still matched the Prometheus answer.
With `perf record -D -1 -e cycles:u -c 2500039`, Hirsel spent 23 of 109
samples in [histogram formatting](https://github.com/hirsel-lang/metrics/blob/3c9e2885fe09f2350b0e6f05cd498151a63c3149/encode.hirsel#L200)
and 14 in [escaping](https://github.com/hirsel-lang/metrics/blob/3c9e2885fe09f2350b0e6f05cd498151a63c3149/validate.hirsel#L64).
Rust spent 30 of 161 in label encoding and 22 in histogram encoding.
These repeated encodes omit the initial snapshot cost on 63 calls.
They locate work but cannot explain the single-scrape timing difference.

### Recording with metrics 609e8fb

[This change](https://github.com/hirsel-lang/metrics/commit/609e8fb17a118467b4657fac925c26b63b7724be)
uses the reserved-name map to locate the family, skips the binary search
when there are no sorted points, and validates labels on a miss. Only a
complete match with a previously validated key can bypass validation.
Unsorted labels still go through sorting and duplicate detection. Each
string of up to eight bytes contributes its length and all its bytes to
the hash. Longer strings still use XXH3. The full-key collision map stays.

On the shared EPYC 7401P we rebuilt both pins with the same release kit
`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`, Rust 1.99.0 and Python
3.14.4. At each width we ran one warm-up and three measured rounds in
the order old pin, new pin, Rust. The adapter picked CPU 6 or the eight
distinct cores `6,18,33,35,43,44,46,47`. Each FIFO-controlled
`perf stat -D -1 -e instructions:u` window ran at 100% counter coverage
with ASLR disabled. The preflight matched all six rows and all 13
vectors. Every measured result matched the update digest. These are
smoke results on a shared machine (load 42.65 to 40.19).

| Workers | Median instructions, 3c9e288 | Median instructions, 609e8fb | Median instructions, Rust | Hirsel reduction |
|---:|---:|---:|---:|---:|
| 1 | 4,642,097,378 | 1,953,975,219 | 1,651,573,336 | 57.9% |
| 8 | 4,723,163,659 | 2,042,843,298 | 1,652,596,884 | 56.7% |

One worker went from 2,321.0 to 977.0 instructions per event against
825.8 for Rust. Eight workers went from 2,361.6 to 1,021.4 against 826.3.

#### Where the instructions went

`hirsel prof exec ./hirsel --pmu instructions --out update.hprof -- update-1 check`
put the most self work in `recent_series` before and `same_labels` after.
To separate the operations inside them we also ran the two release
binaries under Callgrind 3.26 with `--dump-instr=yes`, mapped instruction
addresses to source lines with DWARF and divided by two million events.
The estimates below use inclusive helper counts. The probe and comparison
include their respective source lines, as does family lookup. Counts from
the replay and from storage destruction are shown separately because the
instrumented process runs beyond the hardware counter window.

| One-worker cost in instructions per event | 3c9e288 | 609e8fb |
|---|---:|---:|
| Decode and dispatch the event in the driver | 69.0 | 69.0 |
| Locate family by name | 555.5 | 142.8 |
| Validate canonical labels | 502.0 | 0.51 |
| Hash the labels | 435.0 | 159.0 |
| Search the empty sorted prefix | 64.0 | 0 |
| Probe recent-series map | 54.2 | 54.0 |
| Compare complete key, including call setup | 317.7 | 281.7 |
| Copy label storage excluding allocation | 0.51 | 0.51 |
| Allocate label lists and strings | 0.90 | 0.90 |
| Update reading, including histogram bucket search | 95.3 | 95.3 |
| Release stored labels at registry destruction | 0.88 | 0.88 |

The table isolates operations, leaving call overhead, type and value
checks, point insertion and snapshot work outside the listed costs.
The driver prepares its input strings before recording. The registry
cloned 2,048 lists and 8,192 strings and released 2,048 stored label sets.
Hits borrow the input, with zero allocations, copies or reference-count
changes for labels. Copying was never a large part of this workload.

The remaining gap is 151.2 instructions per event at one worker.
[Rust](peer.rs) selects an already registered family by integer index
before looking up the labels. Hirsel still resolves the family by name
on every event, which alone costs about 143 instructions. Both look up
the series. At eight workers Hirsel also snapshots and combines eight
registries inside the window. Rust shares one and encodes after timing.
The library has no retained series handle. Eliminating even the family
lookup would recover most of the one-worker gap in principle. These
measurements do not establish that a second recording API is needed.

#### For Compiler Core

The generated equality helper for `List[(String, String)]` calls
`list_at` four times on a two-pair hit even though the lengths agree
and the loop bounds both indices. Those calls cost 36 instructions
per event in the original workload. An explicit loop borrowing each pair
once avoids those calls. Comparing each string field separately instead
raised the comparison helper cost from 274 to 328 instructions per hit,
so the registry uses pair equality.

Build this program with `--release --target-cpu x86-64-v3 --grant Args --grant Stdout`
and count the whole process with `perf stat -e instructions:u`. With
arguments `r10000 list` and `r10000 pair`, both printed 2000000 and
retired 472,104,372 and 320,104,374 instructions. The compiler target for
list equality here is the pair loop's 160 instructions per comparison
instead of 236. With `r10001` both printed 0 and took 141 and 88
instructions per comparison. These are isolated loop costs, independent
of registry dispatch.

```hirsel
fn same_labels(a: List[(String, String)], b: List[(String, String)]) -> bool {
    if list.len(a) != list.len(b) {
        return false
    }
    for k in 0u64 .. list.len(a) {
        let x = a[k]
        let y = b[k]
        if x != y {
            return false
        }
    }
    true
}

pub fn main(argv: Args, out: Stdout) -> Result[(), String] waits {
    let a: List[(String, String)] = [("route", "r10000"), ("zone", "z0")]
    let b: List[(String, String)] = [("route", clone(option.unwrap(args.get(argv, 0)))), ("zone", "z0")]
    let mut hits = 0u64
    if args.get(argv, 1) == Some("list") {
        for i in 0u64 .. 2000000 {
            if a == b {
                hits += 1
            }
        }
    } else {
        for i in 0u64 .. 2000000 {
            if same_labels(a, b) {
                hits += 1
            }
        }
    }
    stdout.write(out, "\(hits)\n") ?=> |_| "output"
    Ok(())
}
```
