# Cron schedules

This workload parses five-field cron expressions and steps them through UTC with
[hirsel-lang/cron](https://github.com/hirsel-lang/cron/tree/5309ced9f9e9435645be2c6fb724760e3fc319d8).
The driver uses the package unchanged. [cron.hpkg](package/cron.hpkg) is a pack of
that revision and stays beside this workload. The peer is
[croner 5.1.3](https://github.com/Hexagon/croner-rust/tree/e8e56d02b1572f36ba3495947b35fbafa6fa9b13).
The [Makefile](Makefile) builds it with chrono 0.4.42 straight from rustc, after
checking the archives against [sources.sha256](sources.sha256). Both target x86-64-v3.

## Inputs and comparison

`peer . generate` writes the inputs from one SplitMix64 stream seeded with
`0x43524f4e`, and [corpus.sha256](corpus.sha256) pins them:

* 4,096 distinct expressions with steps, ranges, named months and weekdays, comma
  lists and leap days. When the day of the month and the weekday are both
  restricted, either one matches. Croner runs with that union rule and refuses
  seconds and years.
* 65,536 start times from 1970 through 2099, 16 for each expression.
* 256 malformed or out-of-range expressions.

| Row | Work per invocation |
|---|---|
| `parse` | Parse every expression eight times and keep the schedules |
| `next` | One next occurrence for each of the 65,536 pairs |
| `iter64` | 64 chained occurrences for each pair, 4,194,304 in all |
| `reject` | Refuse every malformed expression 128 times |

`make check` compares the two programs' complete outputs byte for byte: the first
occurrence of each parsed schedule, all occurrences as 64-bit UTC seconds, and one
byte for each refusal. It then checks [answers.txt](answers.txt). The
[laws](hirsel/laws.hirsel) test calendar rollovers, including cases from the robfig and
croniter suites, two complete 64-step batches against Croner's answers, and syntax
refusals.

Inputs, and the parsed schedules for `next` and `iter64`, are ready before the timed
region. Checking and hashing the results come after it. Croner's occurrence search
works on chrono `DateTime<Utc>` values, so its rows include that conversion.

## Reproduce

In a portable bundle, run
`bash hirsel-perf/run --measure --rows cron-schedule-next-iter`. From the source
tree, choose an idle P-core for `CPU`:

```bash
w="$PWD/tools/perf/portable/workloads/cron-schedule-next-iter"
d=$(mktemp -d)
hirsel build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --package-store core/vendor --grant Args --grant Clock --grant Stdout \
    --dir "$d" -o "$d/hirsel"
make -C "$d" -f "$w/Makefile" CPU="$CPU" measure
```

## 29 December 2026 measurements

Core i9-13900, Linux 7.0.0-22-generic, CPU 14 in the isolated performance slice,
governor `performance`. Every event ran at 100% on `cpu_core`, and `cpu_atom` was not
counted. The rest of the host was busy (load 24), so treat wall time as provisional.
Hirsel was the shared kit `6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1` with `--release`.
Croner was built by rustc 1.99.0 (`b940084d7`) with opt-level 3, fat LTO and one
codegen unit.

Each cell is a median over five interleaved pairs. [Raw readings](measurements.tsv)
include the warm-up pair at index zero.

| Row | Engine | Instructions | Cycles | Branch misses | Kernel ms |
|---|---|---:|---:|---:|---:|
| `parse` | Hirsel | 69,099,559 | 13,337,058 | 43,965 | 3.105 |
| `parse` | Croner | 430,985,148 | 133,875,237 | 423,214 | 32.012 |
| `next` | Hirsel | 34,284,268 | 17,100,795 | 85,920 | 3.512 |
| `next` | Croner | 1,042,357,168 | 215,674,932 | 439,834 | 44.345 |
| `iter64` | Hirsel | 2,532,627,449 | 1,053,450,080 | 555,945 | 221.307 |
| `iter64` | Croner | 122,152,141,640 | 24,232,252,954 | 17,972,872 | 5155.296 |
| `reject` | Hirsel | 28,824,206 | 4,930,880 | 911 | 1.088 |
| `reject` | Croner | 186,588,035 | 48,463,793 | 75,898 | 10.685 |

| Row | Hirsel / Croner instructions | Hirsel / Croner cycles |
|---|---:|---:|
| `parse` | 0.1603 | 0.0996 |
| `next` | 0.0329 | 0.0793 |
| `iter64` | 0.0207 | 0.0435 |
| `reject` | 0.1545 | 0.1017 |

## Compiler findings

The profile of `iter64` is led by `std.time.from_days`, `next_after` and
`search_month`, which split a UTC second into calendar fields.

That kit still used seven `idiv` instructions for signed divisions by constants.
Hirsel has since replaced them with reciprocal multiplies in `7827ef198d0`. A build
from a kit with that change has no `idiv` and gives the same four answers.

Rounding each quotient down still costs more than in native code. Hirsel tests the
remainder for zero and for its sign, joins the two flags and selects the lower
quotient. GCC subtracts the sign bit. The
[isolated loop](../../../mine/veins/x64-floor-divide-adjust) takes 1.39 times GCC's
instructions and 1.30 times its cycles. A small part of that gap comes from the
reciprocal itself, where Hirsel corrects an unsigned product with a second constant.

`parse` and `reject` also reload a two-word result with one 16-byte load after the
callee stored it in two parts. This is the existing
[call-result load](../../../mine/veins/x64-call-result-pair-load). With the newer kit
the load blocked about three times per refused expression.
