# All-day recurrence expansion

This workload exercises the DATE subset of RFC 5545 in
[hirsel-lang/formats](https://github.com/hirsel-lang/formats/tree/8bc6c678f0c3eb2ca3e281c1b7a1635d5e52f3dd/packages/rrule).
[parse.hirsel](hirsel/parse.hirsel) and [rrule.hirsel](hirsel/rrule.hirsel)
are unchanged copies from that revision under the [MIT license](hirsel/LICENSE).
The driver shares their module so it can time parsing and expansion separately.
Its oracle also exercises the public `expand` call with empty RDATE and EXDATE
lists and checks that every timestamp agrees with the pre-parsed path.

The peer is [rrule-rs/rrule 0.14.0](https://github.com/rrule-rs/rrule/tree/7fd9b98b5ecf86bc5c88551bd350affdad7898a4/rrule).
The [Makefile](Makefile) builds the pinned source with rustc and verifies
the source archives against [sources.sha256](sources.sha256). The Rust
driver sets `TZ=UTC` because the crate parses a bare DATE as local midnight.
Both engines receive the same bare RRULE strings. All timestamps are signed
Unix seconds at midnight UTC.

## Inputs and comparison

[The generator](hirsel/corpus.hirsel) emits [rules.tsv](rules.tsv) in input
order. Columns are DTSTART, inclusive lower bound, exclusive upper bound,
result limit and RRULE. The first 35 schedules use
[RFC 5545 §3.8.5.3](https://www.rfc-editor.org/rfc/rfc5545#section-3.8.5.3)
calendar dates. They retain the last included date for UTC UNTIL cutoffs,
bound open examples with COUNT and omit sub-day frequencies, BYWEEKNO and
BYYEARDAY. The next 512 use consecutive SplitMix64 words starting at seed
`0x5252554c`. They vary the start date, frequency, filters, interval, count,
cutoff and window, including Monday leap days through 2199.

The final eight rows are malformed. **Native Rust rejects seven.** The
pinned crate accepts `FREQ=DAILY;COUNT=4;UNTIL=20000201` after
`RRule::from_str` and `validate`. The [Rust driver](peer.rs) applies the
mutual exclusion from [§3.3.10](https://www.rfc-editor.org/rfc/rfc5545#section-3.3.10)
to the parsed fields. The oracle reports and asserts the exact native
difference independently. With this validation the two drivers reject all
eight. Hirsel rejects them directly.

Each valid input contributes an ordered UTC series through exhaustion and a
window from that series. The window stops at the first timestamp outside
the upper bound (`end`), at the first additional in-range occurrence beyond
the result cap (`limit`), or at series exhaustion (`exhausted`). The 547
series contain 22,804 timestamps. The windows contain 2,683 timestamps,
with 214 ends, 273 limits and 60 exhaustions. Each invalid input contributes
one `invalid` line. The safety bounds are 4,096 frequency periods in Hirsel
and a 4,097th occurrence sentinel in Rust. Reaching either bound fails the
run. The two bounds measure different things and neither was reached.

| SHA-256 input | Digest |
|---|---|
| 555 TSV records, including windows | `908050b0888b34dac1ba44df00c702ef33a00c6f17af1e4ce698a11d5023bde2` |
| Complete ordered output including stop reasons and rejections | `524bbc543f4c70faf81b4bc88d09aa725f0d219d299944661397b387ac0fabc9` |

`make check` compares the regenerated inputs and the two independent
outputs byte for byte before checking their hashes. The [laws](hirsel/laws.hirsel)
pin the same hashes and test week starts, the year 2100, period exhaustion,
window boundaries and malformed rules.

## Reproduce

In a portable bundle, use `bash hirsel-perf/run --prepare --rows rrule-recurrence-expand`
then `bash hirsel-perf/run --measure --rows rrule-recurrence-expand`.
For a direct run from the source tree, choose an idle Intel P-core with an
idle SMT sibling. The commands below use the CPU number in `CPU` and a
separate build directory.

```bash
w="$PWD/tools/perf/portable/workloads/rrule-recurrence-expand"
d=$(mktemp -d)
cp -R "$w/hirsel" "$d/driver"
hirsel lock "$d/driver" --offline --package-store core/vendor
hirsel build "$d/driver" --release --frozen --target-cpu x86-64-v3 \
    --package-store core/vendor --grant Args --grant Stdout --grant Clock \
    --dir "$d" -o "$d/hirsel"
make -C "$d" -f "$w/Makefile" CPU="$CPU" measure
```

All inputs are ready before the timed region. The `parse` row validates
and drops 555 rules per pass, retaining interval and count or a rejection
marker. The `expand` row materializes all 547 prevalidated series per pass
as UTC seconds using `occurrences` and `&RRuleSet::into_iter`. The `window`
row slices the precomputed series and copies the selected timestamps.
Each driver uses perf control FIFOs around the loop, reads a monotonic
clock inside that interval and serializes and hashes every retained result
afterward. [workload.json](workload.json) pins the three output digests.

## 29 December 2026 measurements

`bazelbox-04`, Intel Core i9-13900, Linux 7.0.0-48-generic, CPU 6 in the
isolated performance slice. The single-core job used a transient unit.
CPU 6 and sibling 7 were 100% idle immediately before the run. Sibling 7
recorded zero busy ticks and 637 idle ticks during it. The rest of the
host was shared and busy (load1 45.29), so treat wall time as provisional.
The selected governor was `performance` and returned to `powersave` on exit.
Every event ran at 100% on `cpu_core` with `cpu_atom` reporting `<not counted>`.

Both builds used x86-64-v3. The shared Hirsel kit was
`243a7f4e4a1d802670a5996f8b933bb875595ead` with `--release`.
Rust 1.93.1 (`01f6ddf75`) used edition 2021, opt-level 3, fat LTO and one
codegen unit. SHA-256 of the prepared executables was
`6d9a3dcf0e6fdf812e9f25a5cbc7588fdea26354a8e68f2d3b87b8afb299299a`
for Hirsel and `7b4c653cf01fcbe1e8c7b57322a5ee7d3a6cf80a08c084287e01ca27ea47f983`
for Rust.

Each cell is a median total per invocation over five interleaved pairs.
[Raw readings](measurements.tsv) include the warm-up pair at index zero.

| Row | Rules | Engine | Instructions | Cycles | Kernel wall ms |
|---|---:|---|---:|---:|---:|
| parse | 35,520 | Hirsel | 216,798,954 | 52,303,330 | 11.376 |
| parse | 35,520 | Rust | 425,985,246 | 107,503,685 | 23.329 |
| expand | 2,188 | Hirsel | 460,469,195 | 99,316,609 | 21.638 |
| expand | 2,188 | Rust | 1,573,593,074 | 329,758,896 | 72.361 |
| window | 35,008 | Hirsel | 15,617,797 | 4,578,462 | 1.986 |
| window | 35,008 | Rust | 18,191,956 | 5,224,682 | 1.904 |

## Compiler evidence

`hirsel prof exec` put set membership first in expansion. A separate
FIFO-controlled cycle profile of the prepared executable attributed 578
of 1,084 samples to `std.set.contains`, 149 to `collect_month`, 84 to
`std.time.from_days` and 66 to `matches_weekday`. The cost of the general
set representation is included. The following three existing reductions
isolate narrower patterns visible in the release image.

* [Linear key scan](../../../mine/veins/x64-linear-key-scan/) covers the
  address calculation in [weekday matching](hirsel/rrule.hirsel#L28).
  At `0x23a67` the loop shifts the ordinal by four before adding the
  base for each 16-byte day. The reduction uses 24-byte entries, where
  GCC advances the pointer with `add $0x18`.
* [String map probe](../../../mine/veins/x64-string-map-get-probe/) covers
  the string keys in [duplicate detection](hirsel/parse.hirsel#L176) and
  [FREQ lookup](hirsel/parse.hirsel#L220). The generated set operations
  call `map_hash:String` at `0x18dbf` and `0x18143`. This is a parser
  cost. The integer sets in the expansion profile use a different key type.
* [Retested conditions](../../../mine/veins/x64-condition-retested/) covers
  the cost of materializing a Boolean and testing it again. In
  [month collection](hirsel/rrule.hirsel#L53) two `sete` results go to
  stack slots and the day loop retests them at `0x23cac` and `0x23cb7`.
  The reduction isolates repeated uses of one predicate.

The [raw reductions](reductions.tsv) use GCC 15.2.0 with
`-O3 -march=x86-64-v3 -ffp-contract=off` and the same Hirsel kit and CPU.
Seven pairs per size alternate which engine runs first. All 63 pairs
matched the recorded single-line outputs. The miner's `veins.evaluate`
checked the sizes, outputs and both counter slopes. Ratios divide the
outer median difference for Hirsel by that for GCC. Linearity divides
the smaller adjacent median difference by the larger, separately for
each engine and counter. All exceeded the miner's 0.85 minimum.

| Reduction | Iterations | Instructions H/GCC | Cycles H/GCC | Instruction linearity H / GCC | Cycle linearity H / GCC |
|---|---|---:|---:|---:|---:|
| Linear key scan | 10003, 2010003, 4010003 | 1.445384 | 1.045413 | 0.999997 / 0.999997 | 0.972301 / 0.992236 |
| String map probe | 100003, 5100003, 10100003 | 2.213214 | 1.220856 | 0.996890 / 1.000000 | 0.917425 / 0.997337 |
| Retested conditions | 1000003, 11000003, 21000003 | 1.750000 | 1.662020 | 1.000000 / 1.000000 | 0.999527 / 0.999475 |
