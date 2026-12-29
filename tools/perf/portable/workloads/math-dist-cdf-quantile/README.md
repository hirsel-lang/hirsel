# math-dist-cdf-quantile

This portable workload admits `hirsel-lang/math` at revision
`bfe74f04103df94f3a355b42d775b14aa7c4b85f`, with the distribution kernels packed
in `package/math.hpkg`. The archive contains the pinned `.hirsel` sources,
`LICENSE`, `NOTICES.md`, and is addressed by the lock root and `sources.sha256`.
The standalone package authority is `hirsel.ai/math_dist_cdf_quantile` so this
consumer can coexist with the other portable workloads' independently pinned
`hirsel.ai/math` package root while retaining the exact requested source
revision.

The corpus uses SplitMix64 seed `0x44495354` and 524,288 queries. Normal rows
cover PDF, CDF, survival, and inverse-CDF regions. Binomial rows cover small,
moderate, and 100,000-trial cases. Poisson rows span rates from 0.05 to 1e5.
The 256-record boundary stream includes NaN, infinity, invalid probability, and
invalid rate inputs. `corpus.sha256` records input and quantized output hashes.

Boost.Math is pinned to commit `fc7881cffec58231af1d11b2b21938053380af75`
(boost-1.93.0) and compiled with clang++ C++20, `-O3 -march=x86-64-v3 -flto
-fno-fast-math -DBOOST_MATH_STANDALONE`. The oracle check compares all output
classes and records maximum observed error. This source revision has 118,523
samples outside the requested 16-ULP and `1e-12` relative-error envelope. The
maximum observed difference is 17,524 ULP and the maximum relative error is
`2.1574807286129535e-12`. The discrepancy is retained in the receipt instead
of being hidden by rounding or a relaxed comparison. Boundary classifications
remain checked exactly.

Run `make check` after building `hirsel`. `make measure` is the reproducible
entry point for the three timed batches. Startup, corpus generation, and oracle
verification remain outside the timed interval.

## 29 December 2026 measurements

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
