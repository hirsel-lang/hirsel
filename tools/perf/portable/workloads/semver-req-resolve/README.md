# SemVer parsing, sorting and package resolution

This workload compares [hirsel-lang/semver](https://github.com/hirsel-lang/semver/tree/a95de5ce31a88e52c50d6c6b68f28696f5ec0c68)
with [dtolnay/semver 1.0.28](https://github.com/dtolnay/semver/tree/7625c7aa3f0e8ba21e099d1765bcebcb72aa8816).
The three library sources in `hirsel/` are verbatim copies of `semver.hirsel`,
`version.hirsel` and `req.hirsel` at the pinned revision. The Makefile checks the
Rust archive against [semver.sha256](semver.sha256) and builds the library with
its `std` feature and the peer with the same flags on both invocations.

```sh
rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
```

## Reproduce

Run from the repository root on Linux. Use a quiet Intel P-core for `CPU`.
The measurement target needs hybrid PMU support, user-space perf counters,
`taskset` and permission to disable ASLR with `setarch`. Use the `check` target
alone to run the oracle without collecting counters.

```sh
export HIRSEL_BIN="$HOME/.cache/hirsel/compiler-kit/hirsel" HIRSEL_RESIDENT_MAX=0
w="$PWD/tools/perf/portable/workloads/semver-req-resolve"
d=$(mktemp -d)
"$HIRSEL_BIN" build "$w/hirsel" --release --frozen --package-store core/vendor \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
  --dir "$d" -o "$d/hirsel"
make -C "$d" -f "$w/Makefile" measure CPU=2
```

The portable runner also runs `make check` during setup. It requires the operation,
pass count, unit count and SHA-256 digest in [workload.json](workload.json) for
both engines on each row. Local `make measure` leaves the paired JSON and perf
CSV files in `$d/results`.

## Frozen corpus and oracle

[corpus.hirsel](hirsel/corpus.hirsel) generates one SplitMix64 stream with seed
`0x53454d56`. The two LF-terminated files use consecutive draws. Fixed examples
cover numeric prerelease order, build ties, the packed-key boundary and `u64::MAX`.
Every sixteenth version is invalid, cycling through leading zeroes, empty
identifiers and overflow in each core field. The other versions include plain
releases, multi-part prereleases, build metadata and combinations of both.

| Input | Lines | SHA-256 |
|---|---:|---|
| versions.txt | 65,536 | `60e776760d3eda47da9390c2207c1644ab6f1243d56ad85ae208bcb82a64baa0` |
| requirements.txt | 2,048 | `0f5c79e3687de9211a72ef170b43e5db9b0fe1d6cbd67e20602ffafcfbce4da9` |

[corpus.sha256](corpus.sha256) also pins 16 malformed requirements.
The 61,440 valid versions form 240 lists of 256 in input order. Requirement
`i` uses list `i % 240`. The queries include caret, tilde, compound bounds,
wildcards, explicit prereleases and an unsatisfiable range.

Both drivers check that they reject exactly the 4,096 invalid versions and all
16 invalid requirements. Setup byte-compares four complete outputs, then checks
[answers.txt](answers.txt).

- Every version's major, minor, patch, prerelease and build fields, or `ERR`.
- The sorted sequence of valid versions. `sort_versions` and `Version::cmp`
  break precedence ties by build metadata.
- All 524,288 `matches` decisions, including 16,485 positives.
- All 2,048 `max_satisfying` results, including 339 with no match. The Rust
  oracle filters the full list and reduces by `cmp_precedence`, ignoring build
  metadata and retaining the first version on ties.

## Timed work

Both drivers load the immutable strings before enabling counters. FIFO controls
bracket the kernel. Startup, corpus generation, validation, output formatting
and SHA-256 hashing stay outside the measured interval.

| Row | Passes | Work per pass |
|---|---:|---|
| parse | 8 | Parse and immediately drop 65,536 results, folding numeric fields or a rejection marker into an ordered guard. |
| sort | 4 | Sort one independent, pre-parsed batch of 61,440 versions in place. |
| resolve | 16 | Parse 2,048 requirements and find the best match in each pre-parsed list. Both drivers skip candidates that cannot improve the current best and store owned winners in a preallocated list. |

The timed digests cover every parse guard, every sorted version or every
selected version including `NONE`, respectively.

## Baseline on 29 December 2026

Intel Core i9-13900, `taskset -c 2`, `setarch x86_64 -R`,
Hirsel kit `de506201b406d9cdf4c83efb5ad59bc731839387` and rustc 1.93.1
(`01f6ddf75`), both targeting x86-64-v3. Each value is the median total
per invocation over five interleaved pairs after one warm-up pair. All four
user-mode events had 100% `cpu_core` coverage and `cpu_atom` reported
`<not counted>` throughout.

| Row | Engine | Wall (ms) | Instructions | Cycles | Branches | Branch misses |
|---|---|---:|---:|---:|---:|---:|
| parse | Hirsel | 26.907 | 410,094,853 | 119,129,969 | 102,744,144 | 954,376 |
| parse | Rust | 14.767 | 208,437,669 | 65,851,888 | 47,215,845 | 883,278 |
| sort | Hirsel | 43.053 | 361,009,788 | 190,539,466 | 51,649,961 | 1,487,285 |
| sort | Rust | 45.192 | 444,916,482 | 195,286,251 | 75,225,592 | 3,114,192 |
| resolve | Hirsel | 65.098 | 644,648,683 | 285,657,155 | 115,671,345 | 4,414,250 |
| resolve | Rust | 47.501 | 391,523,564 | 208,951,053 | 91,024,130 | 3,979,305 |

Hirsel took 1.82× the peer's wall time for parsing, 0.95× for sorting and
1.37× for resolution. The sort incurred fewer than half as many branch misses.

## Measurement on 30 December 2026 (`a95de5ce31a8`)

Same-run 3-way comparison of `hirsel-lang/semver` before (`3cda8bb05aab`) and
after (`a95de5ce31a8`) against `dtolnay/semver 1.0.28` (`rustc 1.99.0`,
`b940084d7`), using Hirsel kit `98a296613334` (`0f24aaf242ca`), both targeting
`x86-64-v3`, `taskset -c 2`, `setarch x86_64 -R`. Each value is the median over
nine rotating 3-way samples after one warm-up round, with 100% user-mode counter
coverage (`cpu_atom` `<not counted>` on Intel).

Intel Core i9-13900 (P-core 2, A/A parse cycles `1.0068×`):

| Row | Engine | Instructions | Cycles | Branches | Branch misses | L1d misses |
|---|---|---:|---:|---:|---:|---:|
| parse | Hirsel (`3cda8bb`) | 392,531,101 | 171,507,753 | 101,977,379 | 973,596 | 46,158 |
| parse | Hirsel (`a95de5c`) | 164,021,730 | 95,557,125 | 38,088,750 | 941,115 | 29,667 |
| parse | Rust (`1.0.28`) | 199,030,769 | 90,515,030 | 47,798,313 | 931,237 | 200,232 |
| sort | Hirsel (`3cda8bb`) | 336,107,110 | 323,280,492 | 46,815,090 | 1,588,319 | 2,553,624 |
| sort | Hirsel (`a95de5c`) | 291,468,279 | 213,991,622 | 40,898,444 | 1,081,647 | 1,580,219 |
| sort | Rust (`1.0.28`) | 351,623,903 | 250,079,202 | 63,356,469 | 3,154,500 | 918,532 |
| resolve | Hirsel (`3cda8bb`) | 287,527,791 | 140,803,587 | 66,219,297 | 463,672 | 337,812 |
| resolve | Hirsel (`a95de5c`) | 234,016,910 | 122,276,648 | 36,631,315 | 298,745 | 1,100,446 |
| resolve | Rust (`1.0.28`) | 388,340,787 | 283,040,723 | 88,534,760 | 3,969,362 | 1,457,377 |

AMD EPYC 7401P (core 2, A/A parse cycles `1.0070×`):

| Row | Engine | Instructions | Cycles | Branches | Branch misses | L1d misses |
|---|---|---:|---:|---:|---:|---:|
| parse | Hirsel (`3cda8bb`) | 392,530,758 | 256,097,438 | 101,977,539 | 1,214,329 | 678,601 |
| parse | Hirsel (`a95de5c`) | 164,021,815 | 125,631,581 | 38,088,835 | 1,000,218 | 638,265 |
| parse | Rust (`1.0.28`) | 199,030,595 | 126,862,113 | 47,798,391 | 990,842 | 474,187 |
| sort | Hirsel (`3cda8bb`) | 336,107,396 | 392,661,104 | 46,815,486 | 1,736,514 | 6,500,598 |
| sort | Hirsel (`a95de5c`) | 291,468,414 | 246,743,090 | 40,898,582 | 1,213,498 | 4,997,978 |
| sort | Rust (`1.0.28`) | 356,192,184 | 318,043,203 | 63,724,214 | 3,848,897 | 6,062,362 |
| resolve | Hirsel (`3cda8bb`) | 287,528,067 | 201,088,104 | 66,219,573 | 663,353 | 5,978,689 |
| resolve | Hirsel (`a95de5c`) | 234,017,030 | 168,102,405 | 36,631,435 | 466,252 | 11,105,358 |
| resolve | Rust (`1.0.28`) | 388,340,967 | 311,172,804 | 88,534,892 | 3,867,799 | 5,674,986 |

On Intel, `a95de5c` cuts `parse` cycles by 44.3% (1.056× peer cycles at 0.824×
peer instructions), `sort` by 33.8% (0.856× peer), and `resolve` by 13.2%
(0.432× peer). On AMD, all three rows beat the peer in cycles (`parse` 0.990×,
`sort` 0.776×, `resolve` 0.540×).

## Optional comparator fields

A short resolution profile pointed to `matches`, `matches_impl` and
`best_satisfying`. In the inlined [prerelease check](hirsel/req.hirsel#L292),
Hirsel materializes the tag and payload comparisons for `c.minor == Some(v.minor)`
with two `sete` and zero-extension pairs followed by `and` and a branch. It does
the same for `patch`. GCC branches directly on a mismatch in the isolated
[C twin](../../../mine/veins/x64-option-equality-materialized/twin.c).

The [reproducer](../../../mine/veins/x64-option-equality-materialized/baseline.hdata)
used GCC 15.2.0 and the same Hirsel kit on P-core 11 of a second host. Seven
pairs per size alternated execution order. Each pair produced identical output,
and swapping the minor and patch operands changed the result at all three sizes.
Both counters ran at 100% on `cpu_core` with `cpu_atom` reporting `<not counted>`.

| Iterations | Hirsel instructions | GCC instructions | Hirsel cycles | GCC cycles |
|---:|---:|---:|---:|---:|
| 1,000,003 | 24,535,623 | 16,471,177 | 12,798,809 | 16,070,197 |
| 11,000,003 | 268,799,191 | 180,042,372 | 139,613,392 | 174,626,225 |
| 21,000,003 | 513,091,105 | 343,639,340 | 259,778,674 | 327,014,527 |

The slope between the first and last medians is 1.493× GCC's instruction
count and 0.794× its cycles per iteration. This isolates an instruction cost.
The experiment does not establish a cause for the end-to-end resolution slowdown.
