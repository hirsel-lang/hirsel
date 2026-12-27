# Opus audio kernels

Run `bash hirsel-perf/run --rows opus-dsp` in a Linux x86-64 bundle with GCC, GNU Make,
AVX2 and FMA. Each row runs on one thread. The three engines process eight
frames per repetition.

| Row | Work on one frame | Unit |
| --- | --- | --- |
| mdct | Forward and inverse 48 kHz CELT transforms at 960, 480, 240 and 120 samples with strides 1, 2, 4 and 8, overlap 120, and mixed radix 2/3/4/5 FFTs | One sample through both transforms |
| pitch | Cross-correlate a 480-sample window at 256 consecutive lags | One lag |
| comb | Switch delay from 107 to 91 over the 120-sample CELT window and filter the remaining 840 samples at constant gain | One output sample |
| lpc | Order-16 FIR followed by order-16 IIR with four-sample feedback groups | One sample through both filters |
| silk | SILK decoder resampling from 16 to 48 kHz, with seven samples of delay, six all-pass sections and eight-tap fractional interpolation | One output sample |
| pvq | Range-decode 256 CWRS codewords, recovering signed pulses, squared norm and collapse mask | One band |

## Inputs and outputs

`peer.c` generates original fixtures under the repository license during setup.
The seed is fixed. The signal mixes noise with a delayed copy. The resampler
takes full-scale signed PCM. Transform plans, window, permutation and FIR taps
come from the same Opus tables compiled into the peers. The file uses
little-endian binary32, 16-bit integers and 32-bit packet lengths.

The scalar encoder searches each band with `op_pvq_search_c`, calls
`encode_pulses` and finalizes a single range stream per frame. Dimensions
range from 2 to 32. The (dimension, pulse count) pairs accompany the stream
as they would come from bit allocation. Decoding stops after the integer
pulse and mask operations, before floating-point synthesis. This fixture
exercises the coding primitives independently of the rest of the codec.

Setup saves the complete scalar result for each row and checks all engines
against it. Each sample repeats the same batch, keeping the eight frames
of the final repetition for the same check. The timer and perf control
window cover only kernel execution, including state initialization and
output stores. File reads, table preparation, encoding, checking and
hashing are outside. Every float bit and every integer must match between
Hirsel and the scalar peer. This includes both transform directions,
the overlap tail, FIR and IIR outputs, IIR memory, SILK history and delay,
every pulse and each decoder field except the buffer address.

The x86 peer has the same exact integer check. Its floating-point check
rejects nonfinite results and uses absolute error to cover cancellation near
zero. The bounds in units of binary32 epsilon at one are 16 for the
transform pair, 128 for the 480-term reduction, 4 for the comb and 8
for LPC. The input magnitude is below 2/3, the absolute LPC coefficients
sum to at most 1/2, and the forward transform includes the FFT scale.
These are fixture tolerances for reordered sums and contraction. The
long unnormalized pitch sum gets the largest allowance. Each engine
reports its actual result digest separately from the checked oracle
digest and maximum absolute error. A failed comparison exits before
emitting a sample.

## Peer and license

[Opus 1.5.2](https://github.com/xiph/opus/tree/ddbe48383984d56acd9e1ab6a090c54ca6b735a6)
is vendored unmodified in `third_party/opus`. Its [BSD notice](third_party/opus/COPYING)
also covers the port. The driver includes modes.c for the static mode and
vq.c for its private mask helper. Both builds use GCC -O3 with variable-length
stack arrays and release assertions. The scalar oracle omits x86 intrinsics
and adds `-ffp-contract=off -fno-tree-vectorize`. The x86 engine uses
`-march=x86-64-v3`, selecting the upstream SSE and AVX2 paths at compile time. Hirsel targets
`x86-64-v3` for the comparison, while the scalar oracle remains unchanged.
Hirsel checks array indices and ordinary integer arithmetic. C uses the
upstream pointer and integer operations without those checks.
