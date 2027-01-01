# Unicode UAX #9 bidi resolution

This workload measures the `hirsel.ai/ui_text` `ui_text.bidi` consumer at the
pinned source revision `3c5047b3274ad99f1f8afdcfa378cf1e035d049a`. It compares
pure-Hirsel screening, level resolution and visual reordering with the
`servo/unicode-bidi` 0.3.18 source at
`580b9c6c68fdb689916017e61d5052be3ed349b5`. Both release builds use Rust 2018
or Hirsel release mode, fat LTO, one codegen unit and `x86-64-v3`.

`peer generate` freezes 65,536 UTF-8 paragraphs from SplitMix64 seed
`0x42494449` into `corpus.bin` and 256 UTF-8 validation cases into `bad.bin`.
Of those, 240 are malformed and 16 complete a valid three-byte sequence.
The corpus is 32,628,282 bytes and covers ASCII fast-path paragraphs, mixed
Arabic/Hebrew and Latin text, European and Arabic-Indic numbers, isolates,
embeddings, paired brackets, neutrals, trailing blanks and over-depth controls.
`corpus.sha256` records the input digests. `peer oracle` records the resolved
level and permutation digest in `levels.bin`, whose digest is recorded by
`levels.sha256`.

The setup oracle compares the needed/has-RTL decision on every paragraph that
has no explicit control, every scalar level and visual index permutation on all
paragraphs, and the accept or reject decision for each validation case. The Hirsel
package has independent ASCII, mixed-level and deep-control laws in `hirsel/laws.hirsel`.

Both engines load the immutable corpus before enabling counters. Each timed
window includes folding the results into a digest. Every sample checks that
digest and the unit count against the frozen oracle and the other engine.

- `needed` checks for explicit controls, then screens only paragraphs without them.
  The denominator is the 19,145,168 UTF-8 bytes screened. Hirsel uses `needed`
  directly. Rust constructs `BidiInfo` before calling `has_rtl`.
- `resolve` resolves 24,239,378 scalars. Hirsel decodes UTF-8 to scalar values
  before resolution. Rust resolves UTF-8 and reads the level at each scalar start.
- `visual` includes that resolution and reorders the resulting scalar levels.
  Its digest covers the permutation indices.

The portable runner interleaves both engines. It starts counters paused and
uses the sample directory's control and acknowledgement FIFOs. The peers read
their fixtures from the setup directory. Each monotonic timer runs between the
enable acknowledgement and the disable request.
