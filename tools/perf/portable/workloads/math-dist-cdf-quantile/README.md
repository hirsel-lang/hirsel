# math-dist-cdf-quantile

The distribution kernels from `hirsel-lang/math` are pinned under
`hirsel.ai/math_dist_cdf_quantile` at package root
`sha256:8a59f7237e5cec986d6df5a42c2e50777d58eaad7cf2e0fbe086d017395c38f3`. The
archive in `package/math.hpkg` includes the five distribution sources,
`LICENSE` and `NOTICES.md`. This authority lets independent math revisions
coexist in the portable workspace. Both source manifests pin the archive
and the adjacent license and notices.

The corpus uses SplitMix64 seed `0x44495354` and 524,288 queries. Normal rows
cover PDF, CDF, survival, and inverse-CDF regions. Binomial rows cover small,
moderate, and 100,000-trial cases. Poisson rows span rates from 0.05 to 1e5.
The 256-record boundary stream includes NaN, infinity, invalid probability, and
invalid rate inputs. `corpus.sha256` records input and exact little-endian
result hashes for each engine.

Boost.Math is pinned to commit `fc7881cffec58231af1d11b2b21938053380af75`
(boost-1.93.0) and compiled with clang++ C++20, `-O3 -march=x86-64-v3 -flto
-fno-fast-math -DBOOST_MATH_STANDALONE`. The C++ peer links OpenSSL libcrypto
for SHA-256 outside the window.
Each numerical comparison requires both at most 16 ULP and relative error
at most `1e-12`. All 256 boundary classifications agree. The two engines
disagree on 56,467 of 524,288 numerical results, with a maximum difference
of 314 ULP and maximum relative error of `3.7961588820605887e-14`.
The previous math pin `bfe74f04103df94f3a355b42d775b14aa7c4b85f` disagreed
on 118,522 results, up to 17,524 ULP and `2.1574807286129535e-12`.

An independent binary128 comparison on these same inputs used the normal
density, complementary error function and quantile bisection, plus log-gamma
masses and descending probability sums for both discrete distributions.
Against that reference, the new Hirsel results had zero misses and a maximum
error of 14 ULP. Boost had 56,172 misses. The peer comparison still reports
all differences outside the original tolerance.
Setup also checks the exact observed disagreement count and extrema. Each
timed sample must match its own engine's SHA-256 over all result bits.

Use the portable runner with `--rows math-dist-cdf-quantile` to run all three
batches, or `make measure CPU=N` after building `hirsel`. Both engines read their
inputs before enabling counters. They time the distribution calls and collection
of one result per query. The monotonic clocks start after the enable acknowledgement
and stop before the disable request. Hashing and validation follow the counter
window.

## 29 December 2026 measurements

These historical counts cover whole processes and the Boost peer used a running
sum. They are not comparable with the current kernel windows and output buffers.
The previous math pin was used for these historical measurements.
The paired receipt in [measurements.tsv](measurements.tsv) contains seven
interleaved pairs per row from test host 5, pinned to P-core 0 on an Intel
i9-13900. `instructions:u` and `cycles:u` were counted on `cpu_core` for every
sample at 100.00% runtime, with `cpu_atom` not counted. Medians are reported
here as instructions, cycles and kernel nanoseconds per batch.

| Row | Hirsel | Boost.Math | Hirsel / Boost.Math |
|---|---:|---:|---:|
| `normal` instructions | 41,136,572 | 86,383,824 | 0.476207 |
| `normal` cycles | 14,774,068 | 22,396,571 | 0.659658 |
| `normal` kernel ns | 3,584,915 | 2,411,481 | 1.486603 |
| `binomial` instructions | 709,257,821 | 897,625,255 | 0.790149 |
| `binomial` cycles | 425,727,355 | 398,649,094 | 1.067925 |
| `binomial` kernel ns | 111,824,010 | 96,803,455 | 1.155165 |
| `poisson` instructions | 474,194,460 | 453,962,583 | 1.044567 |
| `poisson` cycles | 247,784,610 | 202,690,333 | 1.222479 |
| `poisson` kernel ns | 64,506,710 | 49,667,927 | 1.295718 |

The Hirsel executable was inspected with `hirsel prof exec`, `hirsel prof top`
and `hirsel prof annotate`, plus `objdump -d`. The hot paths are the pinned
`erfc_positive_tail`, `standard_quantile`, `std.float.log_parts`, and
`std.float.exp` implementations. The profile shows ordinary scalar arithmetic
and calls into the mathematical kernels, with no isolated compiler codegen
defect distinct from the numerical algorithm. No vein, probe, or liveness-law
entry is admitted for this workload.
