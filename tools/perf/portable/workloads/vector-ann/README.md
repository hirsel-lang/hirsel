# Vector search

The [shared fixture](../../ann/hirsel/ann.hirsel) makes 1,600 signed 384-dimensional
byte vectors and 16 independent queries around eight centres. Each coordinate
adds a PCG draw from 0 through 30 to a centre coordinate from −63 through 33.
Both engines read the same bytes and use squared L2. Each query asks for ten hits.

| Row | Hirsel | USearch |
|---|---|---|
| `ann` | Form B IVF-RaBitQ with three probes over eight clusters | HNSW with search expansion 128 |
| `filtered-1` | The same IVF query with a 16-key bitset | Filtered HNSW over the same keys |
| `filtered-10` | The same IVF query with a 160-key bitset | Filtered HNSW over the same keys |
| `flat` | Form A covering index scan | Exact scan |
| `build` | Insert source rows, train and publish the IVF image | Insert all rows into a reserved graph with construction expansion 64 |
| `compact` | Merge two published 800-row generations to publication | Reorder the graph and vectors with `compact()` |

These are small, clustered inputs. The vector package can widen a filtered
probe to an exhaustive search. Multiplication by 73 modulo 1,600 spreads
allowed keys over all eight centres. The compact row requires the Store to
report both the delta fold and the completed merge. The engines perform
different maintenance work, so compare those costs separately from queries.

Setup computes exhaustive integer distances, breaking ties by key. Both
programs check recall@10 against the 160 reference keys and reject duplicates,
short results or recall below 0.90. The runner also pins the observed hit
count and ordered digest and compares both engines on every sample. Build
and compact run their validation queries after the timer stops.

The runner measures five alternating rounds. Query times exclude index
construction and loading. Each build sample starts with an empty index.
The portable profiler removes `--perf-fifo` and its two paths. In this mode
the program repeats the same batch for 1.8 seconds to collect samples.
Profiles cover the full process, including setup for each maintenance pass.

The portable runner uses [its own workspace pin](package/workspace.hdata).
It loads `package/vector.hpkg`, packed from `hirsel-lang/vector` 1.0.6 at
`3959c9a2de1023fe1e44ec2d953d9fa670bafd9d`. The same consumer inherits the
vector root required by hybrid-search when built in the repository's
[perf workspace](../../../hirsel.hdata).

The current vector head reuses the rotation masks across each writer page, prunes centroid prefixes after an exact incumbent distance, and skips completed Hadamard runs. On the shared Intel P-core, compact measured 0.9401x cycles and build 0.9491x cycles against the old head. Against the previous pin, compact measured 0.9428x and build 0.9539x. Query rows stayed within measurement noise, and all six rows preserved the native hit counts, digests, units, and totals. The compiler comparison is recorded in the [alternating dword blend vein](../../../mine/veins/x64-alternating-dword-blend/main.hirsel), whose hot origin is `hadamard` line 206.

The [peer build](../../ann/Makefile)
uses the three upstream headers and Apache 2.0 license from
[`USearch v2.26.6`](https://github.com/unum-cloud/usearch/tree/v2.26.6)
in `../../ann/third_party/usearch`. The shared peer cache keys the binary
by source files, headers, build recipe and compiler versions.
