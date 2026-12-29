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

`package/vector.hpkg` is packed from `hirsel-lang/vector` at
`4bb161e2925e8da877a215acc2053aa42e17c96a`. The [peer build](../../ann/Makefile)
uses the three upstream headers and Apache 2.0 license from
[`USearch v2.26.6`](https://github.com/unum-cloud/usearch/tree/v2.26.6)
in `../../ann/third_party/usearch`. The shared peer cache keys the binary
by source files, headers, build recipe and compiler versions.
