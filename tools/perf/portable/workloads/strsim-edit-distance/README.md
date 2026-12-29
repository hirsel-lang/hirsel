# Unicode edit distance and ranked suggestions

[Candidate 65](../../../mine/candidates/strsim_edit_distance.json) compares four public
`hirsel.ai/strsim` functions with the corresponding RapidFuzz C++ distance and
similarity functions. Suggestions exercise the same data in the untimed oracle.

## Sources

The [Hirsel driver](hirsel/main.hirsel) builds the unmodified `strsim.hirsel`,
`suggest.hirsel` and `fuzzy.hirsel` from
[hirsel-lang/strsim at a07909fa](https://github.com/hirsel-lang/strsim/tree/a07909fa378e02a1736c633f7c613b9e3075fcdf)
as one module. The fuzzy matcher file supplies the shared ASCII check.
See [LICENSE](LICENSE) and [NOTICES.md](NOTICES.md).

[peer.cpp](peer.cpp) calls the single-pair APIs from `rapidfuzz/distance/` at
[rapidfuzz-cpp v4.2.0](https://github.com/rapidfuzz/rapidfuzz-cpp/tree/f2c8cb2e6a961ec997d2f9e2c61f0fc347bc569d).
The [Makefile](Makefile) verifies the [source archive](rapidfuzz.sha256) before
compiling with `c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17` and links
`libcrypto` for SHA-256. To prepare the archive for offline use, run the
[portfolio entry](../../../mine/portfolio/strsim-edit-distance.hdata)'s
`peer_build_cmd` once on the target host.

## Corpus and oracle

[corpus.hirsel](hirsel/corpus.hirsel) advances one SplitMix64 stream from
`0x53545253`. Four UTF-8 files each contain 4,096 pairs, one per line, with a
single tab between operands and an LF after each pair. The [four SHA-256
digests](corpus.sha256) cover the serialized bytes, including empty fields.

| Pair family | Pairs | Scalars per operand |
|---|---:|---:|
| CLI names and identifiers | 8,160 | 4–32 |
| Symbol paths | 4,080 | 32–128 |
| Prose and diffs | 4,080 | 128–512 |
| Dictionary tie cases, empty operands and `ca` vs `abc` | 64 | 0–8 |

The stream mixes adjacent swaps, insertions, deletions, substitutions and
independently generated text. Of 16,384 pairs, 8,086 contain non-ASCII text,
1,036 are equal and 12 have an empty operand. No normalization or case folding
is applied. Hirsel uses its UTF-8 `String` API. RapidFuzz receives the same
scalar sequences as `std::u32string` values decoded before timing.

`make check` compares every answer in order. The three integer distances
must agree exactly. Jaro–Winkler uses the default 0.1 prefix weight and an
absolute error limit of `1e-12`. The largest observed error was
`1.1102230246251565e-16`. [answers.txt](answers.txt) pins the peer's single-pass
SHA-256 digests of little-endian 64-bit results and the ordered suggestion TSV.
[workload.json](workload.json) also pins the digest over every timed pass,
with separate binary64 digests for the two engines.

Each file's right column forms a 4,096-entry dictionary. The two queries are
the first pair's left and right operands. The latter is a duplicated exact
match. The peer computes unrestricted Damerau distance for every candidate,
keeps distances at most three and orders distinct results by distance then
Unicode scalar order. Ties cross the eighth place. All 64 ranked results
matched byte for byte and `best_match` agreed with the first result for all
eight queries.

## Jaro queues and the Damerau band at `a07909fa`

Jaro keeps a queue of unused positions for each scalar. The window only
moves forward, so each column takes the first position still inside it
without testing every candidate row. All-ASCII input indexes the queues
by byte. Longer Unicode input looks up each scalar once in a table that
packs its code and ID into one word.

Unrestricted Damerau now starts equal-length pairs in the same diagonal
band as the other two distances and keeps any score below 62. The band
stores one 64-row mask per scalar. In this corpus, those pairs accounted
for 60% of the word steps in the full matrix.

Times are median milliseconds over the listed passes. Ratios are median
within-pair changes from `ceb49953`. One warmup and seven interleaved
rounds each ran both Hirsel builds and RapidFuzz on one Core i9-13900
P-core. Its sibling thread was idle, while builds ran on other cores.

| Kernel | Passes | `ceb49953` | `a07909fa` | RapidFuzz | Time | Instructions | Cycles |
|---|---:|---:|---:|---:|---:|---:|---:|
| Jaro–Winkler | 8 | 114.692 | 82.409 | 95.058 | 0.7190× | 0.7606× | 0.7178× |
| Damerau | 2 | 61.173 | 33.632 | 36.856 | 0.5483× | 0.4839× | 0.5478× |
| Levenshtein | 8 | 84.883 | 85.048 | 110.554 | 1.0023× | 1.0000× | 1.0024× |
| OSA | 8 | 92.487 | 91.864 | 124.794 | 0.9948× | 1.0000× | 0.9945× |

Hirsel used `243a7f4e4a1d` and x86-64-v3 release builds with ASLR disabled.
All 96 invocations reported 100% P-core coverage and `cpu_atom` as
`<not counted>`. The integer distances matched RapidFuzz exactly. The
Jaro–Winkler results are bit-identical to `ceb49953`.

## Diagonal band and streaming OSA at `ceb49953`

For equal-length strings, any alignment that moves more than 30 rows
away from the main diagonal needs at least 62 edits to leave and return.
A single word tracks the band and its guard bits. A score below 62 is
exact. Otherwise both metrics reuse the masks to score the full width.
OSA now streams each column through consecutive mask words, carrying a
possible transposition from one word to the next. Unicode patterns with
more than 128 distinct scalars keep the strip algorithm.

Times are median milliseconds over the listed passes. Ratios are median
within-pair changes from `41bf81bc`. One warmup and five interleaved rounds
each ran the baseline, four candidates and RapidFuzz on one quiet Core
i9-13900 P-core. The table shows the candidate that improved both metrics.

| Kernel | Passes | `41bf81bc` | `ceb49953` | RapidFuzz | Time | Instructions | Cycles |
|---|---:|---:|---:|---:|---:|---:|---:|
| Levenshtein | 8 | 112.194 | 85.441 | 108.050 | 0.7665× | 0.7133× | 0.7662× |
| OSA | 4 | 84.840 | 46.157 | 61.833 | 0.5434× | 0.5454× | 0.5454× |

Hirsel used `243a7f4e4a1d` and x86-64-v3 release builds with ASLR disabled.
All 72 invocations reported 100% P-core coverage and `cpu_atom` as
`<not counted>`. Every digest matched RapidFuzz across 131,072 Levenshtein
and 65,536 OSA distances. The five baseline OSA samples included one
105.390 ms outlier. The other four ranged from 84.631 to 85.008 ms.

[The variable funnel shift](../../../mine/veins/x64-variable-funnel-shift/)
isolates the window spanning two adjacent mask words. GCC 15.2 emits
`shrd` where Hirsel uses `shrx`, a subtraction from 64, `shlx` and `or`.
Seven interleaved pairs at each of 100, 20,000,100 and 40,000,100
iterations gave **1.773× instructions** and **0.683× cycles** on the
median counter slopes. Hirsel used fewer cycles despite the extra
instructions. All three outputs matched, and changing the upper word
in the C control changed each output.

## Unicode Levenshtein and optimal string alignment at `41bf81bc`

Levenshtein builds mask rows directly from the Unicode pattern. It
looks them up while streaming the longer UTF-8 operand, avoiding two
arrays of decoded IDs. Patterns with more than 128 distinct scalars
use the existing strip algorithm.

Optimal string alignment (OSA) uses the final column's population
counts to score each block. It reads ASCII bytes directly. A swap can
still span a 64-row boundary, including the last partial word.

Each time below is the median in milliseconds for the listed passes
over all 16,384 pairs. Each ratio is the median within five interleaved
old/new pairs after one warmup. Each round ran the baseline, three
Hirsel candidates and RapidFuzz on the same core. The table shows
the fastest candidate.

| Kernel | Passes | `636fc7e2` | `41bf81bc` | RapidFuzz | Time | Instructions | Cycles |
|---|---:|---:|---:|---:|---:|---:|---:|
| Levenshtein | 8 | 164.950 | 133.840 | 128.841 | 0.8111× | 0.8890× | 0.8112× |
| OSA | 4 | 113.965 | 101.998 | 73.708 | 0.8934× | 0.9392× | 0.8935× |

Hirsel used `243a7f4e4a1d` and x86-64-v3 release builds with ASLR
disabled on one quiet Core i9-13900 P-core. Driver-controlled counters
reported 100% P-core coverage and `cpu_atom` as `<not counted>` across
all 60 runs. The digests matched RapidFuzz for all 131,072 Levenshtein
and 65,536 OSA distances.

## ASCII Levenshtein at `636fc7e2`

The multiword Myers loop stores masks for the same byte contiguously
and keeps each block's two state words together. The same eight passes
over the 16,384 pairs took 140.533 ms at `9d41a595`, 136.624 ms at
`636fc7e2` and 107.689 ms with RapidFuzz. All three produced the same
digest over all 131,072 distances.

These are medians after one warmup and five interleaved samples per
executable on one quiet Core i9-13900 P-core. Median within-pair changes
were **0.9719× time**, **0.9645× instructions** and **0.9720× cycles**.
Hirsel used `243a7f4e4a1d` and x86-64-v3 release builds. With ASLR
disabled and driver-controlled counters, all 18 processes reported 100%
P-core coverage and `cpu_atom` as `<not counted>`.

## Jaro–Winkler and Levenshtein at `9d41a595`

Jaro skips the common prefix while preserving the original match window.
It reuses the edit-distance masks for short Unicode strings and indexes
longer ones by compact scalar IDs. Myers Levenshtein sums the signed
differences in the last column with population counts once per word.

On a quiet Core i9-13900 P-core (`taskset -c 0`), five interleaved
pairs followed one warmup pair. Times are medians for the listed passes
over all 16,384 pairs. Ratios are median within-pair changes from
`e3e90ab4` to `9d41a595`. RapidFuzz ran separately on the same core,
also with one warmup and five samples.

| Kernel | Passes | Before ms | After ms | RapidFuzz ms | Time | Instructions | Cycles |
|---|---:|---:|---:|---:|---:|---:|---:|
| Jaro–Winkler | 4 | 78.723 | 57.431 | 46.861 | 0.7285× | 0.7487× | 0.7283× |
| Levenshtein | 8 | 156.517 | 140.363 | 107.598 | 0.8963× | 0.9300× | 0.8965× |

Both Hirsel builds used release mode, x86-64-v3 and shared self-host kit
`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`. ASLR was disabled.
All 36 processes reported 100% P-core coverage and `cpu_atom` as
`<not counted>`. Both engines repeated their frozen timed digests. The
single-pass oracle matched all three integer distances and 64 ranked
results exactly.
Jaro–Winkler's largest absolute difference was `1.1102230246251565e-16`.

The multiword ASCII loop accounted for 33.5% of Levenshtein's sampled cycles
in a separate profile. It [reads two rows](https://github.com/hirsel-lang/strsim/blob/9d41a5954814636d88be194a55e838627a475041/strsim.hirsel#L254-L255)
whose lengths equal the loop bound. [filled-row-loop-bounds](../../../mine/veins/filled-row-loop-bounds/)
isolates the extra bounds branch before each word. GCC 15.2 walks the
filled row directly. Seven pairs per size gave Hirsel/GCC counter slopes
of **1.119× instructions** and **1.509× cycles**. All three outputs
matched and each changed when the input carry bit was flipped.

## Bit-parallel unrestricted Damerau at `e3e90ab4`

The new kernel computes 64 rows per word, carrying transpositions across
strip boundaries. It reuses the scalar masks and compact IDs used by the
other distances. Long searches with a restrictive cutoff keep the banded
algorithm. All 16,384 unrestricted distances matched RapidFuzz exactly,
including the frozen single-pass digest. All 64 ranked results still agreed.

On a quiet P-core of a Core i9-13900, one 16,384-pair sweep
fell from **1,095.810 ms** at `1ebd48c9` to **30.766 ms** at `e3e90ab4`.
These are independent medians of five interleaved old/new pairs after one
warmup pair. The median within-pair ratios were **0.0281×** time,
**0.0339×** instructions and **0.0281×** cycles. Both binaries used
the release driver built for x86-64-v3 with Hirsel
`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`, ASLR disabled and the same
driver-controlled counter window. All 12 processes reported 100% P-core
coverage and `cpu_atom` as `<not counted>`.

## P-core baseline at `1ebd48c9`

Run `bash hirsel-perf/run --rows strsim-edit-distance` from a portable bundle.
The setup builds Hirsel with `--release --frozen --target-cpu x86-64-v3`.
Both drivers preload their inputs and allocate an output slot per comparison
before opening the `perf stat -D -1 --control=fifo` window. The monotonic clock
covers only the sweeps. Startup, generation, input decoding by the harness,
oracle checks, hashing and output are outside the window. Any scalar decoding
inside the public Hirsel functions remains part of their cost.

Measured on a second host (Core i9-13900, `taskset -c 9`, `setarch x86_64 -R`,
resident workspace checkers disabled), Hirsel `de506201b406d9cdf4c83efb5ad59bc731839387`
and GCC 15.2.0. All 48 invocations reported `cpu_atom` as `<not counted>` and
100% coverage on `cpu_core`. Each cell below is the median of five samples
after one warmup, alternating engine order. Values are totals for the listed
passes. Each pair of values is **Hirsel / RapidFuzz**.

| Kernel | Passes | Wall ms | Instructions (M) | Cycles (M) | Branch misses (M) |
|---|---:|---:|---:|---:|---:|
| Levenshtein | 8 | 205.33 / 146.39 | 3,566.23 / 2,554.52 | 828.67 / 581.23 | 5.611 / 1.908 |
| OSA | 4 | 124.03 / 81.30 | 2,166.34 / 1,556.10 | 502.42 / 326.87 | 3.181 / 0.969 |
| Unrestricted Damerau | 1 | 1,559.20 / 27.24 | 26,226.91 / 460.31 | 5,866.27 / 97.43 | 43.830 / 0.230 |
| Jaro–Winkler | 4 | 157.03 / 66.92 | 1,439.86 / 614.66 | 541.60 / 256.25 | 5.879 / 3.030 |

This was a shared host. Wall time varied most on Jaro–Winkler (110.82–214.28 ms
for Hirsel, 64.60–134.17 ms for RapidFuzz) and RapidFuzz Damerau (23.74–54.42 ms).

## Isolated compiler gap at `1ebd48c9`

The original unrestricted Damerau comparison included a large algorithmic difference.
RapidFuzz updates blocks of 64 cells with bit-parallel operations. The original Hirsel kernel
updated individual cells in the Zhao–Sahni recurrence. A separate five-pass
`hirsel prof exec` capture attributed 9,163 cycle samples, with 38.2% of
sampled cycles in `damerau_levenshtein_within` itself and 31.2% in
`dl_ascii_large`. The capture sampled 82.4% of counted cycles.

At [the left neighbor read](https://github.com/hirsel-lang/strsim/blob/1ebd48c9a7d7a39cb0feed76c9244213a9e15606/strsim.hirsel#L1010), Hirsel reloads the
value stored by [the preceding iteration](https://github.com/hirsel-lang/strsim/blob/1ebd48c9a7d7a39cb0feed76c9244213a9e15606/strsim.hirsel#L1032).
[x64-distance-row-reload](../../../mine/veins/x64-distance-row-reload/)
isolates this dependence in a 256-column loop. In the bounds-check-free loop,
Hirsel stores the new distance and loads it back on the next iteration. GCC
keeps it in `rsi`. Seven paired runs at each of 100, 200,100 and 400,100 rows
gave ratios of **1.140× instructions and 1.732× cycles** on the median counter
slopes. Every ordered output matched, and swapping the diagonal operand in
the C control changed all three outputs.
