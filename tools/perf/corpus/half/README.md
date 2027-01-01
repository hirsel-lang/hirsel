# Binary16 loop shapes

Each row of ledger.tsv identifies the source of a loop shape. The two programs
implement the arithmetic independently on a common 4096-element fixture. The
Rust peer uses F16C conversions and f32 arithmetic, with explicit rounding at
each binary16 operation. The fused calculation retains the low bits of the
exact sum for this fixture by rounding to odd before the final conversion.

Run this shard with the [matched kernel runner](../README.md) on x86-64-v3.
Rates use input elements, including the last incomplete group of a strided
loop. The first input changes on every round. The digest includes the
reduction result or exit position, a rotating output and the final buffer.

## Coverage

inventory.tsv lists rows previously blocked on half precision in the three
source ledgers. The inventory includes both LLVM LoopVectorize and SLPVectorizer.
A shape is a representative calculation. The scope column describes reductions
such as one filter stage or the scale calculation of a block quantizer.

| Corpus | Represented | Other portable arithmetic | Other requirements |
| --- | ---: | ---: | ---: |
| DSP | 16 | 304 | 0 |
| LLVM | 6 | 124 | 13 |
| GCC | 1 | 13 | 0 |

Portable means the scalar width is available. These rows still need their own
ports and checks. The DSP count includes 45 shapes that use `bf16`. The LLVM exceptions
need external functions, target-specific execution or special memory semantics.
LLVM target hints and relaxed arithmetic flags are outside the comparison.
