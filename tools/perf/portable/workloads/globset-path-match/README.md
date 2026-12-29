# GlobSet path matching

This workload times three operations independently. The engines compile the
same ordered pattern set, test whether any pattern matches each path, and
collect every matching index into a reused buffer. Both use case-sensitive
defaults. The suffix and extension rules model ignore files. The workload
does not apply ignore-file precedence or negation.

## Pinned implementations

* [hirsel-lang/glob at 12346a48](https://github.com/hirsel-lang/glob/tree/12346a488894989a6d88f7ca8b7945e19fa4f23b)
  supplies the unmodified [glob compiler](hirsel/glob.hirsel) and
  [set matcher](hirsel/globset.hirsel), with their [MIT license](hirsel/LICENSE).
  Their SHA-256 digests are `edf9f7574c227eaf5b2656e04d309425f8b7b42785bd2d1907a4f17f66fe5964`
  and `1fcb3861bf33377b7f2719a68b60b6249df5b3e795cd4fd70d315a2e5cfae4ea`.
  Build flags are `--release --frozen --target-cpu x86-64-v3`.
* [ripgrep globset 0.4.21](https://github.com/BurntSushi/ripgrep/tree/55f2f69ab9f07eeca80b483668e9d7d4beca8e10/crates/globset)
  supplies `GlobBuilder`, `GlobSetBuilder` and `GlobSet`. The [Makefile](Makefile)
  verifies the published crate's Git revision and [archive hashes](crates.sha256),
  including the six dependencies from its lock. It builds the [driver](peer.rs)
  with `rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
  The library uses its declared 2024 edition. The build reuses a peer with
  matching source, flags, compiler version and binary checksum. On a cache
  miss it reads local crate archives or downloads them from static.crates.io.

## Corpus and oracle

The [generator](hirsel/corpus.hirsel) advances SplitMix64 from `0x474c4f42`
using `std.rand.derive`. Sixteen shared rules and 30 shuffled groups of
eight rules cover exact literals, literal prefixes, recursive `**`, ASCII
classes, brace alternatives, suffixes and extensions. The first 480 paths
exercise every numbered group. The 16,384 distinct repository paths have
depths 1 through 10, including 10,235 with non-ASCII segments. Eight more
paths pair 16, 64, 256 or 4,096 copies of `a` with a final `b` or `c` for
`*a*a*a*a*b`.

`make check` freezes LF-terminated UTF-8 [patterns, paths and malformed
inputs](corpus.sha256). The Rust peer consumes those exact files. Each engine
checks its sorted `matches_into` result against every single-pattern matcher
in index order and checks `is_match` against nonemptiness. The output begins
with a rejection line per malformed class or brace, followed by one line per
path containing a 0 or 1 and all matching indices. The check compares both
streams byte for byte and checks the [frozen output hash](answers.txt).

All 4,196,352 pairs agreed, including hits for every pattern. Both engines
rejected all eight malformed inputs. Of 16,392 paths, 6,402 missed, 1,396
matched once and 8,594 matched multiple rules. One scan produced 9,990
positive booleans and 37,421 indices.

## Reproduction

Run `bash hirsel-perf/run --rows globset-path-match` in a bundle containing
the workload. To run just the oracle from the repository root, use a scratch
directory on the build host.

```bash
export HIRSEL_RESIDENT_MAX=0
w=$PWD/tools/perf/portable/workloads/globset-path-match
out=$(mktemp -d)
"$HIRSEL_BIN" build "$w/hirsel" --release --frozen --package-store core/vendor \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

## Reused parser buffers at `12346a48`

The builder parses each pattern into one token stack that it keeps for the
next pattern. It indexes extensions, literals, prefixes and suffixes without
building the automaton it used to discard. Brace alternatives move to the
pool as one slice, with no list per branch.

The table reports median milliseconds and median within-pair changes
relative to `d2038481`. One warmup and eleven interleaved rounds ran both
builds, `965edbf8`, three other candidates and ripgrep globset on one
Core i9-13900 P-core whose sibling was idle. One unrelated single-threaded
process ran on another core. Hirsel used `243a7f4e4a1d`. Every run
reported 100% P-core coverage and `cpu_atom` as `<not counted>`.

| Operation | `d2038481` | `12346a48` | ripgrep | Time | Instructions | Cycles |
|---|---:|---:|---:|---:|---:|---:|
| Compile 64 sets | 5.770 | 3.949 | 81.758 | 0.6751× | 0.7033× | 0.6725× |
| 65,568 boolean tests | 4.103 | 4.239 | 4.775 | 1.0302× | 0.9999× | 1.0157× |
| 65,568 index queries | 27.527 | 27.187 | 194.024 | 0.9816× | 0.9999× | 0.9982× |

Compilation won all eleven pairs. Boolean tests ran the same instructions
in 1.6% more cycles. All 4,196,352 comparisons and eight malformed inputs
agreed with ripgrep. A rejected pattern leaves the builder usable, which
the driver laws check with each malformed input.

## Directory literals and basename matching at `d2038481`

The compiled matcher recognizes literal directory components such as
`**/src/**`. For a leading `**/` followed by a pattern that cannot cross
a slash, the automaton can start directly at the basename. A terminal
alternation with literal endings can reject a path by its last byte.
Other patterns can rule out a path by an absent required literal run.
The unfiltered Thompson automaton remains the differential oracle for
these shortcuts.

The table reports median milliseconds and median within-pair changes
relative to `965edbf8`. One warmup and five interleaved rounds each ran
the baseline, four candidates and ripgrep globset on a quiet Core
i9-13900 P-core. Hirsel used `243a7f4e4a1d` and the peer used Rust 1.99.0.
All 108 x86-64-v3 runs used disabled ASLR and driver-controlled counters
with 100% P-core coverage and `cpu_atom` as `<not counted>`.

| Operation | `965edbf8` | `d2038481` | ripgrep | Time | Instructions | Cycles |
|---|---:|---:|---:|---:|---:|---:|
| Compile 64 sets | 4.800 | 5.105 | 72.133 | 1.0641× | 1.0652× | 1.0676× |
| 65,568 boolean tests | 17.629 | 3.510 | 4.248 | 0.1991× | 0.1826× | 0.1987× |
| 65,568 index queries | 107.298 | 23.536 | 166.569 | 0.2191× | 0.1862× | 0.2189× |

Compilation cost about 4.8 µs more per 256-pattern set. Every timed
scan reproduced 39,960 positive booleans or 149,684 matching indices.
All 4,196,352 comparisons and eight malformed inputs agreed with ripgrep.

## Required byte pairs at `965edbf8`

Large sets scan each path once to rule out automata whose literal runs
require a missing UTF-8 byte pair or final byte. The matcher still checks
all candidates that survive the filter. All 4,196,352 comparisons and eight
malformed inputs agreed with ripgrep, including the frozen output digest.

We compared `b312eb76` with `965edbf8` on a quiet Core i9-13900
P-core. Both used the same release driver and x86-64-v3 kit
`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`. After a warmup pair, five
interleaved old/new pairs ran with ASLR disabled and counters gated by
the driver. All 36 processes reported 100% P-core coverage and
`cpu_atom` as `<not counted>`. Times are independent medians. Ratios
are the medians of new divided by old within each pair.

| Operation | Old ms | New ms | Time ratio | Instruction ratio | Cycle ratio |
|---|---:|---:|---:|---:|---:|
| Compile 64 sets | 4.618 | 5.147 | 1.109 | 1.052 | 1.108 |
| 65,568 boolean tests | 75.942 | 18.268 | 0.240 | 0.241 | 0.240 |
| 65,568 index queries | 394.401 | 111.635 | 0.283 | 0.283 | 0.282 |

Building the filter cost about 8 µs per 256-pattern set. Both scan
operations returned the same checksums as before.

## P-core baseline at `b312eb76`

Measured on a second Intel Core i9-13900 host with Hirsel
`de506201b406d9cdf4c83efb5ad59bc731839387`, rustc 1.99.0 (b940084d7) and
resident workspace checkers disabled. Each engine preloads the strings, builds one set
and reserves space for 256 indices. The compile row builds and drops 64
more sets. Each scan row reuses the first set for four passes. Startup,
input construction, file reads, oracle work and JSON output lie outside
the timed region. The [row definitions](workload.json) check the operation,
iteration count, units and total compiled patterns, positive tests or hits.

The table reports independent medians of five interleaved pairs after one
warmup pair per row. `taskset -c 0 setarch x86_64 -R` fixed placement and
addresses. Each driver enabled and disabled `perf stat -D -1` through
acknowledged FIFOs around the kernel. All 36 processes reported
`cpu_atom` as `<not counted>`. Wall time comes from each driver's monotonic
clock. The ranges show variation on the shared host.

| Operation | Engine | Wall ms | Range ms | Instructions:u | Cycles:u | Branch misses | Cache misses |
|---|---|---:|---:|---:|---:|---:|---:|
| Compile 64 sets | Hirsel | 10.233 | 6.53–10.94 | 83,537,718 | 37,966,039 | 31,682 | 26,234 |
| Compile 64 sets | Rust | 158.553 | 92.68–165.83 | 1,055,597,811 | 589,757,810 | 3,173,518 | 216,385 |
| 65,568 boolean tests | Hirsel | 99.814 | 92.06–164.36 | 1,777,349,366 | 368,848,514 | 1,151,627 | 177,922 |
| 65,568 boolean tests | Rust | 6.140 | 5.62–9.44 | 72,003,370 | 25,505,301 | 108,920 | 16,442 |
| 65,568 index queries | Hirsel | 500.248 | 479.66–507.81 | 9,097,957,881 | 1,942,754,760 | 5,189,422 | 208,260 |
| 65,568 index queries | Rust | 336.797 | 241.28–430.88 | 2,981,359,515 | 1,377,156,351 | 5,030,578 | 4,158,239 |

## State traversal at `b312eb76`

Separate 16-pass `matches-into` profiles put 47.8% of sampled Hirsel cycles
in `glob.advance` and 32.9% in `glob.epsilon_closure` (`hirsel prof exec`,
220 samples). The Rust profile put 24.9% in the hybrid DFA's
`cache_next_state` and 16.1% in `find_fwd` (`perf record`). These engines
use different search strategies, so the full scan ratios include algorithm
costs.

In [epsilon_closure](https://github.com/hirsel-lang/glob/blob/b312eb760eb5dfbc3f71935573005fce27874122/glob.hirsel#L1514), the loop enters the bit scan
only for a nonzero mask. That proves the trailing-zero count is below 64.
The generated code still tests it against 64 and branches to a trap before
`shlx`. The [reduced loop and GCC twin](../../../mine/veins/x64-nonzero-trailing-zero-shift/)
isolate this path. GCC 15.2.0 at `-O3 -march=x86-64-v3 -ffp-contract=off`
also branches directly on the flags from `blsr`. Hirsel tests the mask again.

Seven pairs per size on P-core 3, with `cpu_atom` uncounted in all 42 runs,
gave matching outputs at 100,003, 2,100,003 and 4,100,003 iterations.
Swapping neighboring bit positions in the twin changed all three outputs.
The outer median differences give Hirsel/GCC ratios of **1.540984×**
instructions and **1.120091×** cycles. The smaller adjacent difference
divided by the larger exceeded 0.997 for both counters on each side.
