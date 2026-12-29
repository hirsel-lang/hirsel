# Planned double-precision Fourier transforms

Run `bash hirsel-perf/run --rows fft-f64` in a Linux x86-64-v3 bundle.
Use `--rows fft-f64/forward-4800` for one length. Setup needs rustc, GNU Make,
tar, sha256sum and curl with access to static.crates.io on a cache miss.

The [driver](hirsel/hirsel.hdata) pins [hirsel.ai/math](https://github.com/hirsel-lang/math/tree/f2710a2c970b2cd7c049f17aa6a9e836243bfbc9)
in its own workspace and keeps the package in its own `vendor/` store.
The [Makefile](Makefile) verifies the eight crate archives and the source revisions of [RustFFT 6.4.1](https://github.com/ejmahler/RustFFT/tree/4758ab0dd6f256c50ac8987c75c9cb96152dc2ca)
and [realfft 3.5.1](https://github.com/HEnquist/realfft/tree/44f36c40413629566566f3165e92ad20ebb0beed).
Both engines target x86-64-v3 with their normal bounds checks. The Rust
driver uses edition 2021, optimization level 3, fat LTO and one codegen
unit. The default RustFFT planner selects AVX with FMA, which the driver
requires. realfft calls that planner at half length for even signals and
full length for odd signals.

| Direction | Lengths |
| --- | --- |
| Complex forward | 256, 1024, 4096, 16384, 65536, 1536, 4800, 12000, 997, 4093, 16381 |
| Complex inverse, real forward and real inverse | 4096, 4800, 4093 |

[corpus.rs](corpus.rs) generates eight signals per length, two sums of
tones, an impulse, a chirp and four bounded noise signals from SplitMix64
seed 0x46465436. The tones and chirp use a fixed polynomial on a quadrant.
Each file stores little-endian binary64 values, real then imaginary per
signal. [corpus.sha256](corpus.sha256) covers all input bytes. Real forward
takes the real part. Real inverse takes the nonnegative bins and zeros
the imaginary DC and even Nyquist components.

A unit is one time-domain point of a length-n transform. One thread
restores the input before each transform inside the counter and clock
window. The complex transforms run in place. Hirsel uses separate lists
and Rust uses interleaved complex numbers, prepared before measurement.
Both inverses include normalization by n, supplied by the Rust driver.
Plans, reusable scratch, input decoding, checks and output stay outside
the window.

Setup checks all four directions at every length. For each signal the
relative L2 error and maximum complex error divided by the peak reference
magnitude must each be at most 5e-14 against the peer. Both forward paths
also check the inverse round trip. Setup checks Parseval within 1e-12
and exact zero imaginary endpoints on real spectra. Each measured sample
folds every output component in order after scaling forward values by
1/n and quantizing on a 2^-16 grid with a fixed fractional offset.
The runner compares these guards, output sizes and point counts.
