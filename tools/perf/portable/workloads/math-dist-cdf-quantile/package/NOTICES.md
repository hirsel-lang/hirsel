# Notices

## Rust libm

`dist/kernel.hirsel` adapts `erfc`. The source is from
[rust-lang/libm at 8f7436d260f000f054042545bb6e4c0d99fe35b2](https://github.com/rust-lang/libm/tree/8f7436d260f000f054042545bb6e4c0d99fe35b2/libm/src/math),
available under the MIT license.

Copyright (c) 2018 Jorge Aparicio

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

The adapted functions carry this original notice:

> Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
>
> Developed at SunPro, a Sun Microsystems, Inc. business.
> Permission to use, copy, modify, and distribute this software is
> freely granted, provided that this notice is preserved.

## rand_distr

The normal Ziggurat X/F tables and R constant come from
[rand_distr at d65b9bbf991e56d8a097a35d934e6f93d9194ac0](https://github.com/rust-random/rand_distr/blob/d65b9bbf991e56d8a097a35d934e6f93d9194ac0/src/ziggurat_tables.rs).
The proposal structure in the binomial sampler also follows its BTPE implementation.
These portions are used under the MIT option of the project's dual license.

Copyright 2018 Developers of the Rand project

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.

## Arm Optimized Routines

`elementary_f32.hirsel` ports the scalar `expf` and `logf` algorithms and their
tables from [Arm Optimized Routines at 6af9c3ffa027a5095cea10cc920a969bffd93ba2](https://github.com/ARM-software/optimized-routines/tree/6af9c3ffa027a5095cea10cc920a969bffd93ba2/math),
used under the MIT option of the project's dual license.

Copyright (c) 1999-2022, Arm Limited.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## CORE-MATH

`elementary_f32.hirsel` ports the binary32 `tanh` and `cosh` of the
[CORE-MATH project](https://core-math.gitlabpages.inria.fr/) as glibc 2.43 ships them in
`sysdeps/ieee754/flt-32/s_tanhf.c` and `e_coshf.c`, with their tables and coefficients,
used under the MIT license.

Copyright (c) 2022-2024 Alexei Sibidanov.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Test references and data

- [glam 26f184c](https://github.com/bitshifter/glam-rs/tree/26f184c/tests)
  (MIT OR Apache-2.0) supplied geometry test cases for rotations, matrix
  inversion, camera handedness, and depth.
- [RustFFT 02ef21d](https://github.com/ejmahler/RustFFT/blob/02ef21d/tests/accuracy.rs)
  (MIT OR Apache-2.0) supplied the structure of the direct DFT comparison.
- [nalgebra 3142794](https://github.com/dimforge/nalgebra/tree/3142794/tests/linalg)
  (Apache-2.0) supplied factorization reconstruction and solve checks.
- [faer 0ecd846](https://github.com/sarah-quinones/faer-rs/tree/0ecd846)
  (MIT) supplied linear-algebra benchmark and backward-error test references.
- [statrs 55dfea2](https://github.com/statrs-dev/statrs/blob/55dfea2/tests/nist_tests.rs)
  (MIT) supplied the NIST certified-values test structure.
- The [NIST Statistical Reference Datasets](https://www.nist.gov/itl/sed/statistical-reference-datasets)
  and their certified values in `stats_nist_laws.hirsel` are public domain.
  The distribution law tables use mpmath values and SciPy critical values.
- `reference_laws.hirsel` pins values computed by NumPy 2.2.6, SciPy 1.15.3
  (both BSD-3-Clause) and mpmath 1.3.0 (BSD-3-Clause) at its stated inputs.

## Algorithms

- M. J. Wichura, "Algorithm AS 241: The Percentage Points of the Normal
  Distribution", *Applied Statistics* 37(3), 477–484, 1988.
- V. Kachitvichyanukul and B. W. Schmeiser, "Binomial Random Variate
  Generation", *Communications of the ACM* 31(2), 216–222, 1988.
- W. Hörmann, "The Transformed Rejection Method for Generating Poisson
  Random Variables", *Insurance: Mathematics and Economics* 12(1), 39–45, 1993.
- M. D. Vose, "A Linear Algorithm for Generating Random Numbers with a Given
  Distribution", *IEEE Transactions on Software Engineering* 17(9), 972–975, 1991.
- P. Pébay, "Formulas for Robust, One-Pass Parallel Computation of Covariances
  and Arbitrary-Order Statistical Moments", SAND2008-6212, 2008.
- C. Loader, "Fast and Accurate Computation of Binomial Probabilities", 2000.
- J. Arvo, "Transforming Axis-Aligned Bounding Boxes", *Graphics Gems*, 1990.

## Optical Recognition of Handwritten Digits

E. Alpaydin and C. Kaynak (1998), [Optical Recognition of Handwritten
Digits](https://doi.org/10.24432/C50P49), UCI Machine Learning Repository.
The [dataset page](https://archive.ics.uci.edu/dataset/80/optical+recognition+of+handwritten+digits)
licenses the data under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

`examples/tensor_train/optdigits.bin` is a binary conversion of the two
8×8 files in the [UCI archive](https://archive.ics.uci.edu/static/public/80/optical+recognition+of+handwritten+digits.zip).
Read `optdigits.tra` followed by `optdigits.tes` in file order. For each
row write each comma-separated decimal integer as one unsigned byte,
without delimiters or newlines. Each record has 64 pixel counts (0–16)
and a digit (0–9). The conversion preserves all values and the original
split of 3,823 training and 1,797 test records.

| File | SHA-256 |
| --- | --- |
| UCI archive | `0d7b054fea010270e9b3f06411c654c5e59547732ad626381980baffe0a23fb0` |
| `optdigits.tra` | `e1b683cc211604fe8fd8c4417e6a69f31380e0c61d4af22e93cc21e9257ffedd` |
| `optdigits.tes` | `6ebb3d2fee246a4e99363262ddf8a00a3c41bee6014c373ed9d9216ba7f651b8` |
| `optdigits.bin` | `a88fcce34a8912ee99fb04893ce831c603fcf73799df3c49e93ec05a736beef2` |

For `hirsel.ai/gpt2`, see [gpt2/NOTICES.md](gpt2/NOTICES.md).
