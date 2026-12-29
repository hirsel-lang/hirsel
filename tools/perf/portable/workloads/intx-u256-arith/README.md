# Fixed-width integer arithmetic

Run `bash hirsel-perf/run --rows intx-u256-arith` from the portable bundle.
The driver calls the published `hirsel.ai/intx` functions. Its peer is
[chfast/intx 0.16.1](https://github.com/chfast/intx/tree/61abddda70b3da9698dd9651dbb0f73fb74f4d88).
Setup verifies the commit and extracts the header from that object. The
single-threaded builds use Hirsel release with `--target-cpu x86-64-v3` and
`c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++20`. Setup prints the C++ version
and needs Git, GNU Make, AVX2 and OpenSSL development headers. The peer uses
unchecked array access. Hirsel keeps its bounds and result checks.

## Input and work

The local SplitMix64 generator starts at 0x494e5458. For each of 65,536
positions it writes three little-endian 256-bit integers (a, b, d) to
`operands.bin`, two more (short, full) to `numbers.bin` and three LF-terminated
lines (short, full, mixed) to `decimal.txt`. The first 12 positions of each
1024-tuple block exercise boundaries, quotient corrections, overflow and ties.
The short numbers have 18 or 19 digits and the full numbers have bit 255 set
(77 or 78 digits). Both formatters return owned strings. Even short strings
exceed libstdc++'s inline buffer.

* Multiplication retains the low 128 or 256 bits. Division returns quotient
  and remainder. Each 256-bit division row truncates d to its specified count
  of 64-bit limbs and replaces a zero top limb with one. The 128-bit row
  alternates one and two limbs of b, using the same top-limb rule. Each
  divisor arrives unprepared. The separate `wide-arith` workload exercises
  word operations with a fixed divisor.
* Rounded multiplication divides the full 512-bit product by unmodified d.
  Positions cycle through floor, ceiling, half-even and half-up. Both engines
  store a status byte and a value (zero on error). The peer adapter checks
  zero, calls `umul`, refuses overflow when the upper half is at least d and
  calls `udivrem` otherwise. It checks the remainder for ceiling, compares r
  with d − r for nearest rounding and checks for overflow on increment.
  These checks and rounding are included in the measurement.
* Array rows use independent inputs. In chains the previous high product
  word, low quotient XOR low remainder, low rounded result XOR status, or
  final digit's low bit is XORed into the next input's low word. Parsing
  selects index i XOR the previous result's low bit. Each pass starts at zero.

## Verification

Setup checks `corpus.sha256`, compares every result byte in zero-round
(log) mode and checks each log against `answers.txt`. Logs use little-endian
integers in result order, status before value, and LF after formatted text.
The untimed special log checks unmodified divisors at both widths, including
64 zero d values. The peer returns two zeros on division by zero, so its
adapter records the refusal separately. Mixed decimal inputs cover lengths
1–78, leading zeros, 2^256, an empty line and a hex prefix. The peer accepts
empty input as zero and recognizes hex, so the adapter rejects both before
calling its parser. Timed parsing uses only valid decimal input.

The perf control window encloses the loops over preloaded inputs and
preallocated output arrays. Each engine serializes and hashes its own final
output after the window. The runner checks both the operation count and the
pinned SHA-256 for each sample.
