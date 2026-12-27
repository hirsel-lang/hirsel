# Stereo sound

Run `bash hirsel-perf/run --rows sound` in a Linux x86-64 bundle with GCC,
GNU Make, AVX2 and OpenSSL development headers. Select one row with e.g.
`--rows sound/hrtf-16`. Each runs on one thread. The driver uses
[hirsel.ai/sound](https://github.com/hirsel-lang/miniaudio/tree/c62935edd865e9c2f5ed7312fa9e6946064325dc/sound)
at the content root in [its manifest](hirsel/hirsel.hdata).

Every case uses 1, 16 or 64 voices and 240-frame stereo output blocks.
A unit is one output frame per voice, except for reverb where it is one
frame of the already mixed bus. These are steady-state sources with
continuous history, starting from rest. Allocation, setup, fixture reads,
checking and hashing are outside the clock and perf FIFO window.

| Case | Work |
| --- | --- |
| voice | Render each mono block separately. At distance two, inverse attenuation and center pan give 1/4 per ear, then voice gain 3/4. The peer expands mono to stereo and applies the combined gain. |
| mix | Accumulate the same voices into a cleared stereo bus in slot order with miniaudio's float mixer. |
| filter | As voice, after the 300 Hz occlusion low-pass. The peer uses ma_biquad with the same normalized Butterworth coefficients and transposed direct form II. |
| graph | Loop stereo clips through Tap, Scale by 3/4 and left-associated Bus nodes. Start each slot with alternating +1/4 and −1/4 linear balance. The peer uses ma_panner in balance mode, volume and mixing. |
| pitch | Feed the same graph through the device producer, 120 input frames at 48 kHz to 240 at 96 kHz. The peer uses ma_linear_resampler with LPF order zero, primed by one silent input and one output so its first phase is 1/2. |
| hrtf | Accumulate alternating ±90° voices at distance two using the reference FIR below. |
| reverb | Process the sum of the stereo clips once per block with the reference reverb below. |

The producer comparison includes queue and graph work. The native peer
specializes the given graph and has no event validation or device queue.
The spatial API computes a Doppler ratio for callers. It does not resample
a voice. The pitch case exercises the package's causal linear interpolator.
Neither peer times device I/O. Hirsel checks arithmetic and bounds, while
the C code relies on fixed buffer dimensions.

## Peers and oracle

The [miniaudio 0.11.22 header](https://github.com/mackron/miniaudio/tree/350784a9467a79d0fa65802132668e5afbcf3777)
is unmodified under the [public domain option](third_party/miniaudio/LICENSE).
The native build uses GCC -O3 -march=x86-64-v3 with SSE2 and AVX2 enabled. Hirsel targets
`x86-64-v3` for the comparison, while the scalar control remains unchanged.
The scalar control uses -O3 -fno-tree-vectorize. Both disable contraction.
HRTF and reverb are our own C references, independent of miniaudio.

* For each ear sum x[t−k] × h[k] for k from 0 to 127 in ascending order,
  starting with zero history. Swap ears for negative azimuth. Multiply
  by 3/8 before accumulating. AVX2 advances sixteen output frames at a time.
* Feed (left + right) / 4 to four parallel combs per ear with delays
  (1116,1188,1277,1356) on the left and 23 frames more on the right.
  Each returns its old sample, updates d = 0.8 × old + 0.2 × d and
  stores input + 0.96 × d (the feedback cap at eight seconds).
  Sum in order and pass through two delays (556,441 on the left, again
  23 more on the right), each storing input + old / 2 and returning old − input.
  Add 3/8 of that result to the dry channel. AVX2 runs eight combs together.

The driver generates original PCM from integer polynomials under the
repository license. [side.ir](side.ir) is row 152 of the package's compact
KEMAR measurements, little-endian i16 pairs from Bill Gardner and Keith
Martin, MIT Media Lab, *HRTF Measurements of a KEMAR Dummy-Head Microphone*,
May 1994, copyright MIT Media Laboratory. [Use terms](https://github.com/hirsel-lang/miniaudio/blob/c62935edd865e9c2f5ed7312fa9e6946064325dc/vendor/kemar/LICENSE).
The shared corpus contains 64 mono and stereo blocks, three dry mixes
and that impulse in binary32. Hirsel verifies the impulse against its own
lookup. Setup creates full PCM oracles with native miniaudio and the scalar
references. Every engine checks every block byte for byte before printing
a sample. The manifest also pins input and output SHA-256 and work counts.
