# Unicode UAX #9 bidi resolution

This workload measures the `hirsel.ai/ui_text` `ui_text.bidi` consumer at the
pinned source revision `3c5047b3274ad99f1f8afdcfa378cf1e035d049a`. It compares
pure-Hirsel screening, level resolution and visual reordering with the
`servo/unicode-bidi` 0.3.18 source at
`580b9c6c68fdb689916017e61d5052be3ed349b5`. Both release builds use Rust 2018
or Hirsel release mode, fat LTO, one codegen unit and `x86-64-v3`.

`peer generate` freezes 65,536 UTF-8 paragraphs from SplitMix64 seed
`0x42494449` into `corpus.bin` and 256 malformed UTF-8 controls into `bad.bin`.
The corpus is 32,628,282 bytes and covers ASCII fast-path paragraphs, mixed
Arabic/Hebrew and Latin text, European and Arabic-Indic numbers, isolates,
embeddings, paired brackets, neutrals, trailing blanks and over-depth controls.
`corpus.sha256` records the input digests. `peer oracle` records the resolved
level and permutation digest in `levels.bin`, whose digest is recorded by
`levels.sha256`.

The setup oracle compares the needed/has-RTL decision on every paragraph that
has no explicit control, every scalar level and visual index permutation on all
paragraphs, and rejection of all 256 malformed inputs. The Hirsel package has
independent ASCII, mixed-level and deep-control laws in `hirsel/laws.hirsel`.

Rows preload the immutable corpus and time only screening, level resolution or
visual reorder. Corpus synthesis, oracle hashing and process startup are outside
these windows.
