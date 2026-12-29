# ROBDDs for compiler equivalence checks

Run `bash hirsel-perf/run --rows bdd-robdd-ite-solver` on Linux x86-64-v3.
Append `/ite`, `/prove` or `/example` to select a row. Setup builds both
drivers and checks the **entire** corpus before any row runs.

[The solver](hirsel/bdd.hirsel) is the copy used by the compiler's
`equivalence.hirsel` at `f3ec4ad3a6c4cc99aec59f1cca7632ab935bbd01`.
Its SHA-256 is `47e15eb6ec3275986b6e5f33cb7244d7c163b76e33b5be65dc6b00390f5c5d34`.
[ir.hirsel](hirsel/ir.hirsel) contains the four list helpers it calls from
that revision. [observe.hirsel](hirsel/observe.hirsel) pre-sizes the tables,
counts reachable nodes and distinguishes exhaustion of the node and step limits.

[The Rust driver](peer.rs) calls [OxiDD 0.13.0](https://github.com/OxiDD/oxidd/tree/1edfce7d7e78282500f6ea2cce885672135d2297)
with `bdd`, `manager-index` and `apply-cache-direct-mapped`. It uses
`BDDFunction` operations, including `ite`, `and`, `or`, `xor` and `not`.
The [Makefile](Makefile) checks [archive digests](sources.sha256), builds
the libraries directly and links the peer with
`rustc --edition 2024 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
Setup needs GNU Make, rustc, curl, tar, sha256sum and cmp.

## Inputs and exact oracle

[corpus.rs](corpus.rs) uses SplitMix64 seed `0x42444431`. Each circuit
in `dag.bin` starts with four little-endian u32 values giving the variable
count, operand width, table capacity and gate count. Each gate has four
u32 fields for the operation and three operands. Both engines read the same
bytes and create variables by increasing level. Boolean references 0 and 1
are terminals. A word circuit starts with one triple of input references
per bit, least significant first. Unused bits are zero.

| Circuit IDs | Input | Initial node and apply capacity |
|---|---|---:|
| 0–2 | N-queens for 8, 9 and 10 rows, using binary column indices and excluding invalid columns and attacks | 1,048,576 |
| 3–258 | 128 circuits each at 16 and 24 bits | 65,536 |
| 259–322 | 64 satisfiable, nonconstant Boolean DAGs over 64 inputs | 32,768 |
| 323–324 | Equality of 20- and 21-bit words, with all left bits ordered before all right bits | 1,048,576 |

The 256 proofs vary operand placement and polarity over eight templates.
They cover commutative sums, subtraction undoing addition, commutative
products, both halves of a wide product, distributivity, quotient and
remainder reconstruction, strict ordering and trichotomy. Adders use
fully symbolic operands with interleaved bits. To keep multiplication
within the compiler budget, the two factors have six and five symbolic
bits in seeded positions. Distributivity uses four, five and four.
The wide case shifts one operand left by `64 - width` so the high half
participates. The two deliberately over-budget cases run only at setup.

`verify` emits a little-endian circuit index (u32) and verdict byte.
A solved circuit adds a u64 witness mask and one u32 reachable-node count
per output bit, including reachable terminals. Boolean circuits retain the
final root. Word circuits retain every input, intermediate word and
predicate, including both outputs of multiplication and division.
Counting starts at each root independently, so allocation order and
unreachable table entries cannot affect equality.

* 128 roots were YES (1), 128 were NO (0), and 67 were nonconstant (2).
  All 92,931 counts agreed. The three queen counts were 883, 4,070 and 10,046.
* Hirsel `example` and OxiDD `pick_cube` both prefer the high branch and
  clear skipped levels. Each driver checks its mask with `holds` or `eval`
  and independently evaluates the original gates. All witness masks agreed.
* Both exhaustion cases returned tag 3 without a verdict or witness.
  Hirsel required the full 1,048,576 nodes with the step budget intact.
  OxiDD returned its allocation error.

`make check` compares all 375,933 output bytes with `cmp` and checks
[the frozen SHA-256 values](corpus.sha256). The 250,000-byte DAG digest is
`446d52f379399466b3e1de685ab39a11a90c4362ef2d47a4a456026bc84a11c9`.
The verdict digest is `5af9d8c3d0d822e5c972de8585939bde2ccd68365eb159032249bb33fb2e7650`.
[workload.json](workload.json) also pins the unit count and output digest for
each timed row.

## Timing

For a standalone check, start in this directory and set `out` to an absolute
writable build directory. Use an available P-core number for `CPU`.

```bash
mkdir -p "$out"
"$HOME/.cache/hirsel/compiler-kit/hirsel" build hirsel --release --frozen \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
  --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" check
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

Both engines preload the immutable DAGs. For each batch of up to eight
independent circuits, Hirsel prepares `2 * capacity` probe slots at half
occupancy and `capacity` memo entries. OxiDD uses
`new_manager(capacity - 2, capacity, 1)` for the same initial node budget
including both terminals. Their node storage and cache replacement
implementations differ. No timed Hirsel table resized.

`ite` measures variable creation and Boolean construction for the boards and
the 64 counterexamples. `prove` measures symbolic word construction and
proof. `example` first builds the 64 roots outside the window, then extracts
1,024 assignments per root. Each driver retains its native assignments
until timing stops and verifies all 65,536. FIFO acknowledgements delimit
the counter windows. Both clocks sum the kernel intervals. Startup, table
preparation, generation, oracle traversal, hashing and teardown are excluded.

[Raw pairs](measurements.tsv) were collected on 2026-12-29 on bazelbox-03,
an i9-13900, CPU 6 with sibling 7 idle, Linux 7.0.0-22-generic, perf 7.0.14,
Hirsel kit `243a7f4e4a1d802670a5996f8b933bb875595ead` and rustc 1.99.0
(`b940084d7`). Each pair ran Hirsel then OxiDD. Pair 0 warmed up each row.
The following are independent medians of pairs 1–5, as totals per row.
All P-core counters ran at 100% and the Atom counters stayed uncounted.
Other CPUs were busy and the governor was `powersave`, so elapsed times
are indicative. The small time difference on `example` is inconclusive.

| Row | Engine | Instructions | Cycles | Kernel ns | Branch misses |
|---|---|---:|---:|---:|---:|
| ite | Hirsel | 300,493,743 | 303,036,314 | 97,599,703 | 643,256 |
| ite | OxiDD | 302,003,034 | 335,209,748 | 120,521,064 | 2,015,941 |
| prove | Hirsel | 756,836,089 | 428,182,526 | 134,880,570 | 1,119,039 |
| prove | OxiDD | 653,387,245 | 548,614,263 | 179,514,045 | 2,686,368 |
| example | Hirsel | 135,523,268 | 38,655,403 | 13,290,870 | 130,507 |
| example | OxiDD | 87,973,376 | 40,296,674 | 13,481,886 | 122,243 |

## Compiler findings

The single-run Hirsel profiles were too sparse to rank sites. In six
separate FIFO-gated `perf record` runs per row, the apply-cache lookup
at [choose](hirsel/bdd.hirsel#L128) accounted for 118 of 297 user-cycle
samples on `ite` and 187 of 427 on `prove`. The unique-table probe in
[place](hirsel/bdd.hirsel#L60) accounted for 128 and 108 respectively.
On `example`, 23 of 48 samples fell on the node lookup and 16 on list
push or reserve. Hirsel grows a list of set levels while OxiDD builds a
cube indexed by variable. Those samples alone cannot isolate a compiler cost.

The `place` loop has two identifiable code generation issues.

* The probe masks the next index by `len - 1` and checks the resulting
  index again at `0x15a08`. This is another origin of
  [masked-slot-bounds-check](../../../mine/veins/masked-slot-bounds-check/).
  The subsequent check on the node ID is independent.
* At `0x15a48..0x15a6e` the generated code materializes all three field
  comparisons with `sete` and `movzbl`, combines the results with two ANDs
  and branches. [x64-record-key-equality](../../../mine/veins/x64-record-key-equality/)
  isolates that sequence by probing 64 inline records with three u64 fields
  on both sides. A fixed-size array removes the dynamic slot check.
  Hirsel retained the sequence at `0x725a..0x7283`. GCC 15.2.0 branched on
  each unequal field at `0x146b..0x1480`. Swapping the two child values of
  the search key changed all three final checksums.

[The reduction](reductions.tsv) ran on bazelbox-05, i9-13900 CPU 14, with
the same kit and GCC `-O3 -march=x86-64-v3 -ffp-contract=off`. All 21 pairs
agreed, with seven repeats at 10,003, 1,010,003 and 2,010,003 searches,
alternating which engine started each repeat. `veins.evaluate` verified
the outputs and slopes. Per search, Hirsel used 590.39 instructions and
148.75 cycles versus 176.32 and 114.69 for GCC. The ratios of 3.348320
and 1.296981 apply only to this search loop.
