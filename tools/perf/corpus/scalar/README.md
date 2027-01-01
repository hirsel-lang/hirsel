# Scalar optimizer probes

The Hirsel package and Rust peer implement 632 small benchmarks. They exercise
arithmetic, comparisons, control flow, list accesses, loops and calls. The
[ledger](ledger.tsv) links 380 of them to source rules. The other 252 include
three dispatch benchmarks and exploratory variations without a confirmed
source match. Running the probes checks the two implementations against one
another. It does not execute the upstream tests or check their compiler flags.

## Inventory

| Tree | Files | Definitions | File only | Ported | Same | Inapplicable | Blocked | Unchecked |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| GCC tree-ssa | 3,042 | 8,908 | 4 | 109 | 188 | 5 | 11 | 8,599 |
| LLVM transforms | 4,020 | 51,693 | 54 | 271 | 211 | 18,952 | 1,697 | 30,616 |
| Total | 7,062 | 60,601 | 58 | 380 | 399 | 18,957 | 1,708 | 39,215 |

Paths and object revisions come from recursive Git tree listings. GCC includes
3,037 C files, four headers and the test harness. The count uses C definitions
after expanding local macros and same-directory includes with system headers
omitted. It includes old-style declarations and functions written in GIMPLE.
Conditional compilation follows one preprocessing configuration.

The LLVM inventory includes IR definitions under PhaseOrdering, InstCombine,
GVN, LICM, LoopStrengthReduce, IndVarSimplify, CorrelatedValuePropagation,
ConstraintElimination, SimplifyCFG, JumpThreading, DeadStoreElimination and
AggressiveInstCombine, including subdirectories. Files without a definition
contribute one item named `(file)`.

The 7,485 ledger rows group items by file and kernel. Unmapped items in a
file share the kernel `-`. Read `items=N` in the note for the item count.
Where a group has several outcomes the note gives each count separately.
The outcome column shows the representative in order of preference from
`ported` through `same`, `unchecked`, `blocked` and `inapplicable`.
A name identifies a representative definition and `*` denotes an aggregate.

- A port isolates the arithmetic or memory rule. Inputs, constants and
  surrounding uses may be simplified. The shape describes this reduction.
- Same requires matching the whole reduced computation. The automated rules
  match pairs of ordered or unordered double predicates, and signed 32-bit
  quotient tests with identical divisors, predicates and thresholds.
  The paired byte-range test also points to its [discovery case](../../discovery/cases/instcombine_cvp/paired-byte-ranges.hdata)
  with the opposite branch polarity. Other related cases remain unchecked.
- Inapplicable covers vector operations, target or exceptional control,
  atomics, volatile effects, explicit undef or poison, relaxed floating-point
  flags, a discarded type check and files without a local definition.
- Blocked means a width has no native Hirsel integer type.
- Unchecked means the item has no verified classification.

Two audits used seeds 2027010101 and 2027010102. Each drew 150 items without
replacement from each of the same and inapplicable populations. The original
rules failed on 148 and 26 respectively. The second sample found no errors in
either category after replacing the rules. These results cover sampled
classifications only. Sparse rules may be absent from a sample.

## Running

Build both binaries in this directory.

```sh
hirsel build . --release --target-cpu x86-64-v3 --report-frames -o /tmp/scalar-hi
rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3 peer.rs -o /tmp/scalar-rs
/tmp/scalar-hi list
/tmp/scalar-rs list
```

Pass a positive round count and a kernel name to either executable. Compare
digests at equal round counts. Each result reports picoseconds per call,
including input generation and any rolling digest in the loop. The memory
cases also hash the final buffer. Stream lengths vary from zero to 64.
A double predicate takes two single-precision bit patterns widened to double,
including unordered inputs. Its result chooses between two word operations.

The program selects one timing function before starting the clock. Each
ordinary timing loop calls its kernel directly. Hirsel uses an explicit final
return and Rust uses `#[inline(never)]`. Trivial identities mix an additional
input into their result to keep a live call. Check release disassembly after
compiler changes. Follow merged Rust timing functions through the case table
and check that the call is inside the loop between clock reads.

Only `dispatch_4`, `dispatch_32` and `dispatch_252` choose a function on every
iteration. Each uses its own table of possible targets, built before timing.
Pin both binaries to the same core, alternate them at least three times and
compare minimum measured costs without subtracting any driver estimate.
