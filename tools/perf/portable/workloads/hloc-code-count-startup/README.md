# hloc code counts and startup

The startup row runs a new CLI process on a small tree. The scan row
measures repeated walks, reads, classification and JSON output in a live
process. Each scan builds fresh counts.

## Code under test

- [htools at 39ae5abe](https://github.com/hirsel-lang/htools/tree/39ae5abe34dfa477d1c285b92f19a0eb7de85a4f)
  supplies `packages/loc` and `tools/hloc/main.hirsel`, including zero-allocation
  extension dispatch, 2 KiB SIMD mask-block scanning, and single-buffer streaming
  for `-j 1`. The CLI adds `--no-ignore` and a request loop around the original
  scan for `--repeat`. It grants one core. The walker comes from the
  [hfd workload](../hfd-walk-startup/README.md) and validates individual
  names from the raw scan_files listing. A separate lock and store pin the same regex and
  scan_files dependencies as hfd, plus term for hloc.
- [tokei 15.0.0](https://github.com/XAMPPRocky/tokei/tree/c14f744716272fadeb27a74443cdffa0af35f82f)
  builds with its Cargo.lock and default features. The Makefile builds
  the stock CLI first. Only the warm example sets the ignore walker to
  one worker by inserting `threads(1)` at its construction site. The example
  calls `Languages::get_statistics` with Rayon on the calling thread, then
  serializes the same fields as hloc. The walker finishes before parsing.
  Both builds target x86-64-v3 with fat LTO and one Rust codegen unit.

## Reproduce

Use an empty working directory on x86-64 Linux, a shared Hirsel kit,
GNU Make 4.3+, Cargo, curl, a C++17 compiler and OpenSSL development
headers. First use downloads the tokei archive and nlohmann JSON header
pinned by `tokei.sha256` and the locked crates. From the repository root, set
`CPU` to an idle performance core on a hybrid Intel host.

```sh
W="$PWD/tools/perf/portable/workloads/hloc-code-count-startup"
P="$HOME/.cache/hirsel-bench-peers/hloc-code-count-startup"
mkdir -p "$P"
make -C "$P" -f "$W/Makefile" peer
make -C "$P" -f "$W/Makefile" subject check HIRSEL="$HIRSEL"
make -C "$P" -f "$W/Makefile" measure CPU="$CPU"
```

The portable runner copies the four cached peer and harness binaries to
its setup directory and binds the subject there. Select
`hloc-code-count-startup/startup` and `hloc-code-count-startup/scan`.

## Corpus and oracle

SplitMix64 starts at `0x484c4f43`. Each tree gives equal file counts to Rust,
C, C++, Go, Python, JavaScript, TypeScript and Shell. The largest paths
have 15 extra directory components. The files mix CRLF and LF, trailing
blank lines, nested Rust comments, raw strings, templates and Python triple
quotes containing comment delimiters. Go uses single-line backticks because
the two scanners disagree on multiline Go raw strings.

| Tree | Files | Bytes | Code | Comments | Blanks |
|---|---:|---:|---:|---:|---:|
| small | 32 | 262,095 | 6,023 | 3,432 | 1,765 |
| full | 1,024 | 8,380,799 | 193,020 | 109,269 | 56,927 |

`corpus.sha256` fixes all 1,075 paths and file digests, including controls.
The driver compares each tokei report with a separate hloc invocation,
rejects duplicate paths and inaccurate counts, and compares every language
and total against both CLIs and the frozen summaries in `answers.txt`.
Both warm adapters must reproduce the full answer twice. Both CLIs must
exit 1 for a missing path with a diagnostic and empty stdout.

Both tools skip the unknown and binary extensions. Stock tokei counts
NUL-containing files with recognized extensions. For the separate mixed
control, the driver checks the first 8 KiB for NUL and passes those paths
to tokei with `--exclude`. It independently verifies hloc skips each of
the eight files and keeps the eight adjacent text files despite the
`.gitignore`. Neither timed tree needs any exclusions.

## Measurement

Each round first alternates hloc and tokei, then runs each alone to
attribute user instructions and cycles. Each arm gets one untimed warmup.
The startup window covers 201 launches per engine from just before
`posix_spawn` through stdout EOF. The filesystem is warm. Both CLIs use
`--no-ignore`. The stock CLI writes per-file reports as part of its JSON
and uses its default walker on the pinned core with `RAYON_NUM_THREADS=1`.
hloc writes summaries with `--json -j 1`. The scan window covers 31
requests per engine from sending a byte to reading the final JSON newline.
Both processes stay alive and return compact summaries.

The harness checks status and retains replies for exact comparison after
disabling perf. Fixture preparation, digesting and JSON comparison run
outside the window. Counts include driver and pipe overhead. The
`results/` directory holds raw perf CSV and per-round JSON with median
and nearest-rank p95 times. The Makefile requires 100% running time for
each positive `cpu_core` event and `<not counted>` for each `cpu_atom` event.

## Admission results

On 29 December 2026, `taskset -c 3 setarch x86_64 -R` pinned both engines
to one Intel Core i9-13900 P-core. The Hirsel compiler was
`243a7f4e4a1d802670a5996f8b933bb875595ead` and rustc was 1.99.0.
The table gives the median of five paired rounds for each statistic.
All 4,640 timed replies, including the separate counter runs, matched.

| Row | hloc median ns | hloc p95 ns | tokei median ns | tokei p95 ns | tokei / hloc median |
|---|---:|---:|---:|---:|---:|
| Startup | 755,146 | 798,303 | 2,877,927 | 2,954,736 | 3.81× |
| Scan | 14,097,714 | 15,598,695 | 36,603,833 | 40,882,350 | 2.60× |

| Row | Engine | Instructions per request | Cycles per request |
|---|---|---:|---:|
| Startup | hloc | 4,799,146 | 1,947,345 |
| Startup | tokei | 18,499,713 | 6,597,869 |
| Scan | hloc | 140,102,626 | 43,224,771 |
| Scan | tokei | 546,272,280 | 150,740,280 |

The startup comparison includes different JSON output volumes. The
five warm round medians ranged from 13.07 to 15.34 ms for hloc and
34.41 to 39.86 ms for tokei.

### Current pinned results (`htools` `39ae5abe`)

On 29 December 2026 on test host 5 (`taskset -c 10 setarch x86_64 -R`,
one Intel Core i9-13900 P-core), with shared Hirsel kit `1af6fe6e6c1e`
(`digest=505c439ecc2b`) and `rustc 1.99.0`, five paired rounds produced
the following medians (`cpu_atom` `<not counted>` and `cpu_core` 100.00%
across all 30 CSVs; exact SHA-256 parity across all timed replies):

| Row | hloc median ns | hloc p95 ns | tokei median ns | tokei p95 ns | tokei / hloc median |
|---|---:|---:|---:|---:|---:|
| Startup | 2,243,058 | 2,525,716 | 6,246,371 | 7,420,981 | 2.78× |
| Scan | 12,186,254 | 13,465,563 | 40,054,124 | 43,586,806 | 3.29× |

| Row | Engine | Instructions per request | Cycles per request | hloc / tokei insns | hloc / tokei cycles |
|---|---|---:|---:|---:|---:|
| Startup | hloc | 2,992,511 | 2,488,187 | 0.162× | 0.256× |
| Startup | tokei | 18,506,385 | 9,730,272 | | |
| Scan | hloc | 86,277,090 | 32,617,930 | 0.158× | 0.216× |
| Scan | tokei | 546,282,393 | 150,789,091 | | |

## Extracted compiler case

An independent `hirsel prof exec` capture at 177 Hz over 850 requests
recorded 6,411 samples. `hirsel prof top --by self` ranked
`hirsel.ai/loc@0/loc/tally` first at 22.5% of sampled cycles. The profiler
reported degraded quality with 196 failed unwinds, zero lost samples and
92.1% of the counted period sampled. `hirsel prof annotate` attributed 93
samples to [line 421](hirsel/loc/loc.hirsel#L421).

For each nonzero newline mask, the loop isolates its lowest set bit.
That bit is positive, so subtracting one cannot borrow. In the release
binary, `objdump` shows `test`, `je`, `blsi`, `mov`, `sub $0x1`, then a
redundant `jb` at 0x237b9f. The
[x64-isolated-bit-underflow](../../../mine/veins/x64-isolated-bit-underflow)
reproducer keeps this mask loop and sums text bits under the prefix.
Hirsel retains the same branch at 0x724c. GCC and Clang use
`blsi`, `lea -0x1`, `and`. The microbenchmark ratios cover the entire
loop, including other differences in generated instructions.

The same core ran seven repeats at 10,003, 2,010,003 and 4,010,003
iterations, reversing engine order on even repeats. Each binary produced
identical stdout at each size. Both C builds used
`-O3 -march=x86-64-v3 -ffp-contract=off`. Ratios divide Hirsel's increase
in median counts between the smallest and largest sizes by the C twin's
increase. Both adjacent slopes agreed within 1% in every series.

| C compiler | Hirsel / C instructions | Hirsel / C cycles |
|---|---:|---:|
| GCC 15.2.0 | 1.093× | 1.156× |
| Clang 21.1.8 | 1.311× | 0.999× |

All 30 workload and 63 compiler windows passed the P-core checks.
The Atom PMU reported `<not counted>` for all 186 readings.
