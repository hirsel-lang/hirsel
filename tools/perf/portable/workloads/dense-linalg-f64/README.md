# Dense double-precision linear algebra

This workload exercises the public matrix API of `hirsel.ai/math` and
[faer 0.24.4](https://github.com/sarah-ek/faer-rs/tree/0539947ffb757a739d7e703a7d2fa0c792a909c1).
The independent workspace locks the Git revision of math. The portable runner
resolves it from the bundled package store at `runner/vendor`. The peer build
checks the crate archives against `crates.sha256`, verifies the faer release
commit, and uses the locked dependencies with only faer's std and linalg
features. Both builds target x86-64-v3. Rust uses opt-level 3, fat LTO and
one codegen unit. Each sample runs on one pinned CPU with bounds checks
enabled. The peer selects `Par::Seq`, checks for one task before and after the
window, requires pulp V3 and AVX2 with FMA, and excludes AVX-512 hosts
because the matrix multiplication dispatcher also checks the CPU directly.

## Inputs and operations

`corpus.rs` generates these inputs from scratch using SplitMix64 with seed
0x4c494e41. Each file holds the operation number, rows m, columns n, width w
and work per iteration as little-endian u64 values, then the matrices A and
B as row-major little-endian binary64 values. The manifest covers every byte.

* Square products and partial-pivot LU use strictly diagonally dominant
  matrices. LU includes a solve with one column or, at n = 256, also 32.
* Cholesky solves a system with matrix AᵀA + nI. Both triangles are present.
* Householder QR uses a general matrix with one right-hand side. Both engines
  apply the reflectors and solve with R, keeping the first n rows without
  constructing Q. The rectangular case has 512 rows and 128 columns.
* Matrix-vector multiplication and transpose use the same 512-square input.

Both engines prepare native storage before measurement. Hirsel computes AB
in row-major storage. faer computes BᵀAᵀ in column-major storage, then reads
the transposed result. Both perform mnw multiply-adds. Other operations take
the same logical matrices in each engine's preferred order. Products and
transpose reuse a destination. Each factorization restores A and its right
hand side by cloning inside the window. faer allocates its permutation,
reflector coefficients and scratch before the window. Hirsel owns its
factor storage and allocates the rest inside the window: pivot indices and
room for four columns for LU, strengths and a column for QR. From 48 columns
on, QR takes 73 cells per row and 1280 more, for a block of 32 reflectors, a
strip of eight columns and one column. Applying its reflectors takes four
columns. The solve overwrites the restored RHS.
The clock and perf FIFO surround only the repeated operations.

Each unit represents a mathematical multiply-add. Both engines round its
product and sum once. With k from 0 through n−1, LU counts
Σ k² and Cholesky counts Σ k(k+1)/2, plus n(n−1)w for either solve.
QR counts Σ (2(m−k)−1)(n−k−1+w) plus n(n−1)w/2. These counts exclude
norms, divisions and square roots. Matrix-vector multiplication counts mn.
Transpose uses one unit per element.

## Checks

A zero repetition argument performs one operation and saves the full output
for setup. The oracle computes double-double dot products and residuals
using error-free product and sum corrections. It bounds relative Frobenius
product error and ‖AX−B‖/(‖A‖‖X‖+‖B‖) for square solves by n times binary64
epsilon. For QR it also bounds ‖Aᵀ(AX−B)‖/(‖A‖²‖X‖) by the same amount.
Only this last bound applies to the inconsistent rectangular system.
Transpose must match bit for bit. Eight singular and eight indefinite
diagonal inputs must fail at the prescribed index. faer LU returns a
permutation even on singular input, so the adapter inspects the diagonal
of U for the first zero or nonfinite pivot in these cases.

Every measured output must match its engine's verified bytes. The two
engines also compare an ordered guard over every component quantized to
1/4096, the output length and the work count. All checks precede reporting.
