# Sparse rows

Run `bash hirsel-perf/run --rows sparse` in the unpacked bundle. Each row runs
one single-threaded kernel on the same little-endian fixture in Hirsel, C++ and Rust.
For example, `sparse/small-kron-bfs` selects direction-switching search.

## Fixtures

`generate.cc` takes the base-two log of the vertex count, `uniform` or `kron`,
and an output path. It uses GAP's Mersenne Twister blocks of 262144 candidates
with seed 27491095 plus the block number. Uniform endpoints use the low bits.
Kronecker initiator probabilities are 0.57, 0.19, 0.19 and 0.05. A specified
Fisher-Yates shuffle permutes IDs. Reverse arcs are added, loops and duplicates
removed and each row sorted. The graph has three candidate edges per vertex.
A second independent matrix (`.b`) uses one and adds 10000 to the seed. The
triangle input (`.tri`) is the same graph with IDs in descending degree order,
breaking ties by old ID. All fixtures are generated for this benchmark.

Files contain a vertex count, a source vertex, n + 1 CSR offsets and the
columns. Every field is an unsigned 32-bit word. Small graphs have 1024
vertices, large ones 2097152. The source is the first vertex of degree six
or a maximum-degree vertex if there is none. For weighted operations,
nonzero k has value 1 + k mod 7 in CSR order.

## Work and checks

| Operation | Measured work | One unit |
|---|---|---|
| `spmv` | Unsigned weighted matrix times x, with x[j] = 1 + j mod 251 | One arc |
| `pagerank` | Uniform initialization and four synchronous pull iterations in binary64, damping 0.85, without dangling mass redistribution | One arc per step |
| `bfs` | Depth initialization, queue push, bitmap pull and conversions using GAP's 15 and 18 thresholds | One input arc |
| `dense` | Symbolic count, output allocation and numeric Gustavson product with dense column marks | One candidate product in the numeric pass |
| `hash` | The same product using per-row capacity planning, timestamped keys, linear probing and accumulation into output slots | One candidate product in the numeric pass |
| `triangles` | Intersect sorted prefixes for u > v > w | One input arc |
| `build` | Count, prefix sum and stable scatter from destination-ordered edge pairs obtained by transposing the symmetric graph | One arc |

The dense peer gathers its sums from a separate array. Hirsel reuses the
mark array for one-based positions in the output, adding repeated terms
directly to their first slot. A position from an earlier row is at most the
current row's starting offset. The numeric hash pass uses the same rule,
storing that position in the high word of each key and the column in the
low word. Table sizes and the order of probes are the same in all three programs.

The input arc denominator is independent of early exits. Product timing
includes workspace allocation. Other rows reuse allocated buffers. Parsing,
fixture conversion, sorting the product for comparison, checksums and output
are outside both the monotonic timer and the performance-counter window.

Setup compares entire vectors (including floating-point bits), depths
(0xffffffff for unreachable vertices), counts, CSR offsets and columns, and
product offsets and every sorted column-value pair. The two products also have
to agree with each other. Every sample checks the work count and a digest over
every output word in discovery order. Triangle counts accumulate across
rounds. Hirsel checks indexing and uses unsigned modular arithmetic for the semiring.
The generated inputs bound each SpMV sum by 2097152 × 7 × 251 and each
product entry by 2097152 × 49, so both fit in 32 bits. C++ assumes the valid inputs
and representable results of this generator. All three use the same summation order.

## Native sources

The serial peer uses GAP's `-std=c++11 -O3 -Wall` with `-ffp-contract=off`
for reproducible floating-point operations. No OpenMP runtime is needed.

* [GAP](https://github.com/sbeamer/gapbs/tree/941462c7c42e786e4e006a9211b0576ef78d23f7)
  supplies the generator and graph algorithms. [BSD notice](third_party/gapbs/LICENSE).
  Adaptations use flat arrays, depths instead of parents, synchronous rank
  updates and explicit intersection endpoints.
* [SuiteSparse GraphBLAS](https://github.com/DrTimothyAldenDavis/GraphBLAS/tree/7d4d263278f6583806c77e6e70a0a43c4a4dc723)
  supplies the unmasked coarse saxpy3 algorithm. [Apache notice](third_party/graphblas/LICENSE).
  The adaptation works by rows with unsigned arithmetic and one task. It
  omits masks, format selection and special cases for singleton or dense rows.
  The workload has no external GraphBLAS dependency.

## Rust comparison

`peer.rs` implements all seven operations using safe Rust and the standard
library. Setup compiles it with rustc 1.99, optimization level 3 and one
codegen unit. The same fixtures, complete output comparisons, timing markers,
work counts and digest checks apply to all three engines. No third-party Rust
dependencies or network access are required.

Rust and Hirsel use a visited bitmap for pull traversal, iterating the unset bits
and gathering the next queue from set bits. The C++ control visits every vertex
during those passes. All three choose directions at the same thresholds.
Rust uses one-based positions for numeric products, as Hirsel does. The
symbolic pass in Rust also uses one-based positions as row marks.
