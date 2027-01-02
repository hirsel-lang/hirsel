# hfd-walk-startup

Measure the time to the first stdout byte and to a successful exit for a fresh
file finder process. The startup row searches a small tree. The other seven
rows compare complete walks and filtered output on the same larger tree.

## Sources

- [htools at dd997275](https://github.com/hirsel-lang/htools/tree/dd9972757ac2381f8862655c838b092a93cb63f9)
  supplies `tools/hfd/main.hirsel` and `packages/fswalk`. The walker passes raw path bytes to
  scan_files and validates the UTF-8 of each returned name before filtering.
  The packaged CLI grants one core and distinguishes
  argument errors (exit 2) from I/O errors (exit 1). Upstream returns 1 for both.
  The local workspace pins glob, regex, unicode, scan_files, scan and lz4 in
  `core/vendor`. Its regex 2.8.5 differs from the shared perf workspace's 2.7.0.
- [fd v10.5.2](https://github.com/sharkdp/fd/tree/b2a287b3993768e0ec52f0852916917f23fb2a38)
  builds from the archive verified by `fd.sha256`, using its Cargo.lock and
  default features. This revision requires Rust edition 2024 for let chains.
  The candidate's edition 2021 would require source changes. The release
  profile sets opt-level 3, fat LTO and one codegen unit. Both binaries target
  x86-64-v3.

## Reproduce

Run from the repository root on x86-64 Linux. The peer preparation needs
Cargo, curl and network access on first use. The harness uses a C11 compiler
and OpenSSL libcrypto. The Hirsel build and subsequent checks work offline.

```sh
W="$PWD/tools/perf/portable/workloads/hfd-walk-startup"
P="$HOME/.cache/hirsel-bench-peers/hfd-walk-startup"
S=$(mktemp -d)
mkdir -p "$P"
make -C "$P" -f "$W/Makefile" peer
cp -p "$P/fd" "$P/fd.tar.gz" "$P/driver" "$S/"
(cd "$W" && hirsel build hirsel --frozen --package-store ../../../../../core/vendor \
    --target-cpu x86-64-v3 --rebind-dir root="$S" -o "$S/hfd")
make -C "$S" -f "$W/Makefile" check
make -C "$S" -f "$W/Makefile" measure CPU=2
```

Choose an idle P-core on a hybrid Intel host. The measurement target includes
the check. Set `CASES="startup full extension"` for only those three rows.
The portable runner invokes each engine separately with its own perf window.
The `measure` target interleaves the two engines for wall time and then
collects counters separately per engine.

## Inputs and equality

SplitMix64 starts at `0x48464431`. The two trees contain exactly 64 files in
8 directories and 16,384 files in 1,024 directories, counting the ignore
files and excluding each tree's root directory. The large tree has 128
branches eight directories deep. File names span 12 extensions. The root
ignores build, vendor and log files. Nested rules at levels two and five
exercise CSV and text exclusions and explicit exceptions for unit logs and
source CSVs. Hidden paths have separate queries. Broad negations that also
whitelist hidden names fall outside this comparison because the finders
disagree on whether they override hidden-file filtering.

`corpus.sha256` freezes both path-sorted file manifests, including each
file's content digest, and the query arguments and expected statuses.
`answers.txt` freezes path counts, byte lengths and output digests.
The oracle launches both programs under `LC_ALL=C` with one worker.
The extra fd switches `--no-require-git --no-ignore-parent` make the fixture
rules independent of the host checkout. Each of 17 queries must return its
exact status and identical sorted stdout bytes. Duplicate paths fail.
Only directory queries strip one optional trailing slash. Invalid flags and
missing paths must have empty stdout.

## Measurement

An untimed launch warms the dentries and captures the expected answer.
Each trial starts immediately before `posix_spawn`, reads one byte from the
stdout pipe, drains the rest and waits for exit. The startup row alternates
501 launches per engine. Walk rows use 21 launches per engine. All captured
outputs are sorted and checked after the measurement window. The JSON lines
in `results/` give medians and nearest-rank p95 values in nanoseconds.
The separate CSV files record user instructions, cycles, branches and
branch misses with ASLR disabled. The target checks every event for a
positive core count and `<not counted>` on the Atom PMU.

## Admission measurement

Measured on 29 December 2026 on an Intel Core i9-13900, P-core 2, with
`taskset -c 2 setarch x86_64 -R`. The shared Hirsel kit revision was
`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`. The peer was built with
rustc 1.93.1. All 17 oracle queries and every timed output matched.
The ratio divides the fd median by the hfd median. Walk rows show elapsed
time to exit. Times vary with CPU frequency and host load.

| Query | hfd median ns | hfd p95 ns | fd median ns | fd p95 ns | fd / hfd |
|---|---:|---:|---:|---:|---:|
| startup, first byte | 355,873 | 532,034 | 887,716 | 1,417,381 | 2.49× |
| startup, exit | 407,842 | 604,759 | 979,721 | 1,485,998 | 2.40× |
| full | 10,129,272 | 10,816,969 | 14,513,279 | 15,554,405 | 1.43× |
| visible | 13,027,746 | 13,213,179 | 18,187,206 | 18,417,272 | 1.40× |
| extension | 10,244,239 | 10,710,713 | 16,436,915 | 17,337,562 | 1.60× |
| glob | 9,466,669 | 9,626,847 | 15,159,419 | 15,770,630 | 1.60× |
| depth | 2,434,745 | 2,707,362 | 4,478,229 | 5,034,476 | 1.84× |
| substring | 8,319,764 | 12,591,804 | 11,833,175 | 17,534,534 | 1.42× |
| regex | 7,697,714 | 10,519,366 | 12,027,113 | 15,953,227 | 1.56× |

User-mode counts per launch include the driver’s spawn, pipe and wait
operations. Each of the 16 perf windows recorded all four events on
`cpu_core` with `cpu_atom` reporting `<not counted>` for all 64 readings.

| Query | Engine | Instructions | Cycles | Branches | Branch misses | Miss rate |
|---|---|---:|---:|---:|---:|---:|
| startup | hfd | 395,283 | 487,383 | 81,814 | 2,848 | 3.481% |
| startup | fd | 2,243,166 | 1,820,046 | 458,134 | 16,075 | 3.509% |
| full | hfd | 28,695,367 | 11,422,621 | 5,904,576 | 45,068 | 0.763% |
| full | fd | 57,993,129 | 25,077,148 | 10,387,540 | 71,825 | 0.691% |
| visible | hfd | 57,498,719 | 22,564,192 | 12,604,319 | 93,472 | 0.742% |
| visible | fd | 88,381,782 | 34,682,906 | 16,335,064 | 136,478 | 0.835% |
| extension | hfd | 29,989,017 | 12,637,901 | 6,268,226 | 52,148 | 0.832% |
| extension | fd | 89,094,299 | 33,103,885 | 16,799,336 | 136,095 | 0.810% |
| glob | hfd | 29,551,595 | 12,353,362 | 6,180,823 | 52,471 | 0.849% |
| glob | fd | 82,644,687 | 32,052,089 | 15,336,708 | 129,233 | 0.843% |
| depth | hfd | 12,648,781 | 4,894,954 | 2,682,905 | 25,929 | 0.966% |
| depth | fd | 26,739,485 | 11,176,204 | 4,825,586 | 45,672 | 0.946% |
| substring | hfd | 50,416,382 | 18,386,042 | 11,769,468 | 80,418 | 0.683% |
| substring | fd | 86,283,970 | 33,059,763 | 15,851,981 | 143,699 | 0.907% |
| regex | hfd | 34,912,351 | 14,758,269 | 7,263,860 | 65,084 | 0.896% |
| regex | fd | 87,941,363 | 33,647,585 | 16,697,280 | 144,886 | 0.868% |

The hfd walks used fewer instructions and finished faster in every row.
No distinct scoped-callback or filter code generation loss met the 1.15×
threshold for a standalone vein.
