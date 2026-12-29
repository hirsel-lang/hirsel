# Scalar `std.float` transcendentals

Each row calls one public function from toolchain `std@1` on 1,048,576
binary64 inputs. The native peer calls the public scalar `exp`, `exp2`, `log`,
`log2` and `pow` symbols from [Arm optimized-routines v26.07](https://github.com/ARM-software/optimized-routines/tree/4be260a5117480382690c6d8c300bc784e927d76/math).
The Makefile verifies the archive against `arm-routines.sha256`. Both sides
target x86-64-v3. The C build uses `cc -O3 -DNDEBUG -march=x86-64-v3
-fno-fast-math -ffp-contract=off`. Explicit fused operations stay enabled.

## Reproduce

From the repository root with GNU Make, curl, a C compiler and OpenSSL
development headers installed, use a separate output directory.

```sh
w="$PWD/tools/perf/portable/workloads/std-float-transcendentals"
d=$(mktemp -d)
hirsel build "$w/hirsel" --release --frozen --package-store core/vendor \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
  --dir "$d" -o "$d/hirsel"
make -C "$d" -f "$w/Makefile" check
"$d/hirsel" run ln 8
"$d/peer" run ln 8 "$d"
```

`make check` generates the corpus, checks all six input digests, compares
every output and checks the report against [answers.txt](answers.txt).
It leaves the inputs in place for timing. The portable runner repeats the
output digest and guard checks for every sample.

## Frozen inputs and oracle

Row `i` in the table starts SplitMix64 at `0x4d415448 + i * 0x100000001b3`
with zero-based indexing. Each draw uses the top 52 bits as a fraction in
`[0,1)`. Files contain little-endian IEEE-754 words. The power row interleaves
each positive base with its independently drawn exponent.

| Row | Input interval | Exact matches to public Arm | 1 ULP | Max ULP |
|---|---|---:|---:|---:|
| exp | [−10, 10) | 1,048,576 | 0 | 0 |
| exp2 | [−10, 10) | 1,048,197 | 379 | 1 |
| ln | [0.000001, 1000000) | 1,048,534 | 42 | 1 |
| log2 | [0.000001, 1000000) | 1,048,535 | 41 | 1 |
| pow | [0.125, 8) × [−8, 8) | 1,048,576 | 0 | 0 |

All 5,242,880 interior results must also match the shared table and polynomial
evaluation bit for bit. For `exp` and `pow` this is the public Arm routine.
For `ln` and `log2`, Hirsel uses the two-part logarithm from Arm's `pow.c`,
with split base conversion for `log2`. For `exp2`, Hirsel uses the
`exp` polynomial after base-two reduction. [shared.c](shared.c) exposes these
three evaluations only to the oracle. Arm's standalone functions use other
polynomials. Their independent outputs must stay within one ULP and match
their own pinned SHA-256 digests. Both engines consume the full corpus.

The separate edge file contains 46 pairs. Unary rows use the first word.
The cases cover both zeros, subnormal and normal boundaries, the largest
finite values, negative domains and integer powers, infinities, NaNs, and
neighbors of six exponential thresholds. All 230 comparisons have zero ULP
error. Zeros and infinities must match in sign, and a NaN must correspond
to a NaN. Raw hashes retain differences in NaN sign and payload.

## Timing

Both engines read the input and touch every output page before enabling
counters. Each timed pass overwrites the full contiguous buffer and XORs
one result word into a guard. The clock stops before disabling counters,
hashing the final buffer and writing JSON. The portable runner uses one
warmup and five interleaved samples per engine, eight passes per sample.

The admission run used an i9-13900 P-core (CPU 0), `setarch x86_64 -R`,
Hirsel `6ceb70bdeb` and GCC 15.2.0. FIFO-controlled `perf stat` recorded
`instructions:u,cycles:u,branches:u,branch-misses:u`. All 60 launches showed
100% coverage on the core counters and `<not counted>` on every Atom event.
Pairs below are Hirsel / Arm medians per result, except for misses per
million results. Wall time varied on the shared host.

| Row | ns | ns ratio | Instructions | Cycles | Branches | Misses/M |
|---|---:|---:|---:|---:|---:|---:|
| exp | 3.67 / 2.81 | 1.31× | 69 / 47 | 16.75 / 12.15 | 6 / 5 | 12.8 / 11.1 |
| exp2 | 4.39 / 2.33 | 1.89× | 65 / 44 | 20.08 / 10.60 | 9 / 5 | 20.4 / 11.4 |
| ln | 11.84 / 2.83 | 4.18× | 215 / 57 | 57.60 / 13.49 | 24 / 5 | 21.7 / 12.6 |
| log2 | 14.04 / 4.06 | 3.46× | 241 / 63 | 65.24 / 19.45 | 24 / 5 | 21.3 / 14.4 |
| pow | 24.10 / 10.36 | 2.33× | 384 / 121 | 113.11 / 49.26 | 48 / 7 | 37.8 / 13.0 |

Separate `hirsel prof exec` captures attributed 59.9% of sampled cycles to
`exp` and 30.2% to `exp_cell` in the first row. The second spent 36.0% in
`exp_scaled` and 33.7% in `exp_cell`. The two-part `log_parts` accounted for
92.7% of `ln`, 65.7% of `log2` and 35.9% of `pow`. Its FMA residual calculation
moves scalar operands through integer registers and checks for NaNs.
The [standalone reduction](../../../mine/veins/x64-f64-fma-residual/)
reproduces those instructions with bounded inputs and matching sums of
result bits. It measures 33 versus 12 instructions per iteration. This
isolates one code generation cost. The logarithm algorithms also differ.
