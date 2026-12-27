# Audio PCM

Run `bash hirsel-perf/run --rows audio-pcm` in a Linux x86-64 bundle with GCC, GNU Make and AVX2.
The rows measure the `hirsel.ai/audio_pcm` package on one second of audio, on one thread.

| Kernel | Work |
| --- | --- |
| `fir` | Resample 44.1 to 48 kHz or 48 to 16 kHz with the package's Standard quality, including the filter design |
| `biquad` | Filter with one second-order section in transposed direct form II, starting from rest |
| `encode` | Apply a gain of 1.125, round to nearest with ties to even, saturate and store signed PCM16 |
| `decode` | Read signed PCM16 into binary64 samples in [-1, 1) |

A row is named after its kernel, its input rate (44 or 48) and its number of channels. The unit is
one input sample. `fir` and `biquad` take two channels one after the other, as the package's API
does. Every call allocates its own output.

## Filter quality

Both sides use a Kaiser window with beta 5 and ten zero crossings per side, as SciPy's
`resample_poly` does, so they have the same response. The figures come from the measured response
to an impulse at every phase. Frequencies are relative to the lower of the two Nyquist rates.

| Conversion | Passband ripple up to 0.84 | At 1.0 | Stopband from 1.16 |
| --- | --- | --- | --- |
| 44.1 to 48 kHz | +0.021, -0.014 dB | -6.02 dB | -53.5 dB |
| 48 to 16 kHz | +0.021, -0.014 dB | -6.02 dB | -53.3 dB |

`./native generate HZ CHANNELS 1` writes those impulses.

## Inputs and outputs

`peer.c` generates the input from a fixed-seed integer generator under the repository license.
Setup saves the Hirsel output of each row. Both peers then have to reproduce it: every byte for
`encode` and `decode`, and within 2e-14 for `fir` and `biquad`, where the largest sample is below 2.
The peer's reduction adds the FIR products in another order. A mismatch stops the setup. The
manifest also pins digests of every input and of the Hirsel output, and every timed run repeats the
comparison before it prints a sample.

The timer and the perf window cover the calls and their allocations. File reads, conversion of the
input to binary64, checks and digests are outside.

## Peer and license

`third_party/scipy/signal.h` holds C versions of the inner loops of `_upfirdn_apply` and `_sosfilt`
from [SciPy 1.14.1](https://github.com/scipy/scipy/tree/92d2a8592782ee19a1161d0bf3fc2241ba78bb63)
under its [BSD license](third_party/scipy/LICENSE). `peer.c` designs the filter and converts samples,
using SIMD for the encoder.

Both builds use GCC `-O3 -fopenmp-simd -ffp-contract=off`. `native` uses `-march=x86-64-v3`. `sse2` stays
on baseline x86-64. Hirsel now targets x86-64-v3 for the main row, while the sse2 control remains
baseline so the difference between the controls is what wider vectors are worth. All three engines refuse nonfinite samples. Hirsel also checks
array bounds and integer overflow.
