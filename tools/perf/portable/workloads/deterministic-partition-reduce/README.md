# Deterministic partition reduction

Run the portable workload `deterministic-partition-reduce`. Its 48 rows cover
both algorithms, two distributions, four sizes and 1, 2 or 4 workers. For
example, select `deterministic-partition-reduce/fixed-hot-4194304-w4`.
The driver binds collections under an empty authority ceiling. It passes
the task launch and join callbacks to
`collections.reduce.partition`. The caller counts as one worker.

## Inputs and expressions

The resident columns are a byte service ID, unsigned 32-bit latency and binary64
weight. Uniform keys take bits 24–31 of `2654435761 * i + 12345`. Hot input
replaces fifteen of every sixteen keys with 7. Latency is
`(48271 * i + 97 * (i >> 7) + 17) % 1000003`, weight is latency divided by
10.0. All rows use zero-based indices. The input bound of 4,194,304 keeps
every bin count and sum below 2^42, so wrapping u64 additions are exact.

| Rows | Blocks of up to 4,096 | Logical partials in merge order |
|---:|---:|---|
| 4,095 | 1 | 4,095 |
| 4,096 | 1 | 4,096 |
| 4,097 | 2 | 4,096 + 1 |
| 4,194,304 | 1,024 | 4 × 1,048,576 |

* **fixed** uses oneTBB `parallel_for` and the same logical ranges as
  Hirsel. Every range accumulates 256 counts, 256 sums and a scalar weight.
  Each weight starts at +0.0 and adds in increasing index order. Merge the
  partials into +0.0 in range order. The serial control updates integer bins
  directly and observes the same weight boundaries. Floating-point comparisons
  use all 64 bits.
* **integer** drops the weight arithmetic. The oneTBB control uses
  `parallel_deterministic_reduce` with grain 4,096 and exact integer joins.
  Its split tree can differ because all possible integer sums are exact.

## Reproduction and checks

The nested workspace pins `hirsel.ai/collections` 1.2.0 at
`7ea07dbfe476f77d4c8082e06a9195b286b75c9b`. The portable bundle carries its
verified content from `core/vendor`. Setup builds with the frozen lock and
uses the bundle's package store. The Makefile builds
oneTBB at `5a6bcec8168f94b8b7974398bc3cd4776ed94e31` in Release. The driver
uses C++20 with `-O3 -DNDEBUG -march=x86-64-v3 -ffp-contract=off`. Hirsel uses
`--release --target-cpu x86-64-v3`. Setup needs Git access to the pinned
source or the checked Git archive in the mine peer cache.

Setup compares both complete column streams, then checks the digests in
`corpus.sha256`. Bytes are concatenated by column, little endian. Each
oracle checks every count, sum and weight bit against its serial reference
three times at each worker count. Setup also compares the two complete
answer files against each other and the frozen digest. Answer order is
uniform then hot, ascending sizes, fixed then integer. Each answer stores
256 u64 counts, 256 u64 sums and the weight bits. Hirsel also checks byte
concatenation, empty input, excess workers, failed and cancelled helpers,
rejected input, byte refusal and restoration of all loaned cores.

## Measurements

Use a machine with distinct physical cores at logical CPUs 0, 2, 8 and 10.
Each parallel arm gets the first 1, 2 or 4 of these CPUs. The serial arm
uses CPU 0. Both engines materialize the columns and run a complete warm
call before enabling counters. Each timed call includes range selection,
task creation or pool dispatch, synchronization, partials and final merge.
Per-call result consumption adds the same indexed count and sum to a token.
The last complete report is checked after counters stop. Pool initialization,
column generation and oracle work stay outside the measured interval.
Hirsel's dedicated helper launch is paid on every call that needs it.

The runner rotates engine order, skips one warmup sample and reports five
samples. Elapsed time is per call. Counters aggregate user instructions
and cycles over all workers per input row. Use `hirsel prof exec` with
`--mem=exact --no-cpu` on a separate run and inspect `hirsel prof peak-mem`
to distinguish the reducer's allocations from the resident columns. A report
has 4,104 bytes of payload. At most four partials coexist with the accumulator.
Each of up to three helpers has a 256 KiB budget, separate from its task
record and result. A reservation is a limit, not a resident allocation.
