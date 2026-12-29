# hfzf fuzzy filtering and startup

This workload compares [htools](hirsel/NOTICE.md) at
`78df9dd3cb5a00d5d79f29f4d7dde977092fb2be` with skim 5.9.0 at
`fe2bfbed9f85712e31d4fd5fedb6f15a81bb1a57`. Both release builds target
x86-64-v3. Cargo uses an explicit Linux target to keep the target flags
off host build scripts and procedural macros. The CLI and warm peer use
the same release profile, fat LTO and one codegen unit.

From this directory, build into a separate directory and check the corpus
and answers with the following commands.

```bash
setup=$(mktemp -d)
make -C "$setup" -f "$PWD/Makefile" HIRSEL="$HOME/.cache/hirsel/compiler-kit/hirsel" check
```

## What must agree

[driver.rs](driver.rs) draws paths and identifiers with SplitMix64 seeded at
`0x48465a46`. Each of the 64 cold lists contains 256 repository paths. The
warm list has 200,000 distinct lines (14,930,527 bytes). The 32 ASCII queries
span lengths 2 through 16 and include dense hits, camelCase, snake_case,
selective matches and misses. [corpus.sha256](corpus.sha256) covers all
67 inputs including the empty file. [answers.txt](answers.txt) pins the
query and warm input hashes, canonical cold output, each warm match count
and multiset digest, and the ordered top-eight results.

An independent forward subsequence scan checks both CLIs line for line
after sorting, preserving duplicates. Every warm query runs in both modes.
`hfzf` defaults to case-sensitive matching and takes `-i` to fold case.
The corresponding skim options are `--case respect` and `--case ignore`.
Skim uses Arinae with typo tolerance disabled. An empty result requires
empty stdout, no diagnostics and exit 0 from hfzf or 1 from sk.

Both libraries must find the same lines as the CLIs. Scores differ between
the algorithms. The oracle checks descending scores and input order for
ties in each full ranking. It also checks the entire hfzf output order,
`--limit 8` against its prefix, and both timed top-eight batches against
their own full rankings, including scores and original line bytes.

## Timing

- `startup` runs one fresh process per list, alternating case modes for
  each query. The timer spans spawn, stdout drain and exit. Each sample
  reports the cost per invocation across 64 processes.
- `warm-respect` and `warm-ignore` each run 32 queries in one single-threaded
  process with the two input files already in memory. Hirsel calls
  `fuzzy.filter`. The [Rust adapter](peer.rs) builds a `FuzzyEngine` per
  query, walks the lines, retains match results, stable-sorts by descending
  score and truncates to eight. Each unit is one full 200,000-line query.
  Both programs signal readiness and completion and retain the results
  until the driver ends the counter window. Serialization and SHA-256
  run after that window.

### Bounded ranking

For a limit of eight, hfzf retains scores and line offsets in a min-heap.
It recovers the winning lines and their match positions after scoring.
For case-insensitive matching on ASCII text, a scan for either case of each
query byte rejects impossible lines. Non-ASCII queries or inputs still use
the Unicode matcher.

On Intel P-core 6, five pairs after warm-up compared this pin with
`14064d78132d327f61bf002ec36dae50c2792147`. Both used the same compiler
and target as the original run below. Each pair ran the old build first.
The median ratios of new to old were as follows.

| Row | Cycles | Instructions |
|---|---:|---:|
| Startup | 0.9547 | 0.8764 |
| Warm, sensitive | 0.7925 | 0.9193 |
| Warm, insensitive | 0.6875 | 0.7371 |

### Original comparison with skim

[Raw totals](measurements.tsv) for htools `14064d78` include one warm-up pair (0) and five
interleaved pairs (1–5). Each cell below is the independent median of
the five totals divided by the unit count, rounded to the nearest integer.
The run used Linux, Intel Core i9-13900 P-core 14, `taskset`,
resident workspace checkers disabled, Hirsel `243a7f4e4a1d802670a5996f8b933bb875595ead`
and rustc 1.99.0. The sibling was idle at the start. The powersave governor
remained active and other cores were busy, so elapsed times can vary.
All 36 samples counted both user events at 100% on `cpu_core` with
`cpu_atom` reporting `<not counted>`.

| Row | Engine | ns/unit | Instructions/unit | Cycles/unit |
|---|---|---:|---:|---:|
| Startup | Hirsel | 553,465 | 1,078,460 | 562,746 |
| Startup | skim | 4,555,953 | 3,590,613 | 3,518,859 |
| Warm, sensitive | Hirsel | 77,313,867 | 1,078,284,105 | 259,602,511 |
| Warm, sensitive | skim | 78,559,163 | 879,070,704 | 300,089,732 |
| Warm, insensitive | Hirsel | 156,710,512 | 2,388,803,453 | 548,572,308 |
| Warm, insensitive | skim | 114,905,651 | 1,342,165,164 | 443,262,987 |

## ASCII lowercase branch

`hirsel prof exec` on the insensitive batch identified `strsim.align`,
`subsequence`, `folded` and `std/char/to_ascii_lower`. The capture had
incomplete unwinding. A separate pinned `perf record` captured 3,999
samples with zero losses. The release image calls `to_ascii_lower`
at `0x204f5f`. Its uppercase check at `0x20800a` uses `lea -0x41`,
`cmp $0x19`, `ja` and a conditional addition of 32. Samples in this
helper also cover call and step accounting.

The [reduction](../../../mine/veins/x64-ascii-lower-branch/main.hirsel)
puts the range test directly in the loop to exclude those calls.
Every folded value changes the running hash, which supplies the next
character. GCC 15.2 and Clang 21.1 retained the shift, mask, range
comparison, conditional move, XOR and multiply. Changing the adjustment
from 32 to 31 changed the first answer from `12468634056934078322` to
`376829643017518468`.

Seven repetitions at each of 100,003, 10,100,003 and 20,100,003 iterations
gave identical ordered answers across the three builds. Median differential
cycles per iteration were 9.95 for Hirsel, 9.04 for GCC and 9.01 for Clang.
Hirsel and GCC both retired about 12 instructions per iteration. Hirsel
missed about 0.206 branches per iteration while GCC's miss count stayed
flat. Disabling GCC if-conversion restored the branch and cost 10.91
cycles per iteration. This isolates a code generation opportunity in the
range test. The complete filter also pays for Unicode traversal, scoring,
allocation and sorting.

## Sentinel stores

The insensitive profile identified `hirsel.ai/strsim@1/strsim/align`.
At line 201 of strsim's `fuzzy.hirsel`, a gap resets the run field to
`-1`. The current release binary loads all ones with `movabs` at
`0x204500` and stores that register at `0x20450d`.
The [reduction](../../../mine/veins/x64-sentinel-store-register/main.hirsel)
isolates a loaded slot and its sentinel write. GCC 15.2 writes the same
value directly with a sign-extended immediate. Hirsel retires 11 instructions
per iteration and GCC retires 10. Across seven pairs at three sizes,
the cycle ratio was 0.995. The extra instruction cost no measurable cycles
in this loop.
