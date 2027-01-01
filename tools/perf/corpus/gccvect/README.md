# Vectorizer loop probes

Each row of [the ledger](ledger.tsv) accounts for one C file under
`gcc/testsuite/gcc.dg/vect` at the recorded revision. Each port isolates
one arithmetic pattern. Files with several functions or loops contribute
a single example. An automated pass over source and scalar IR selected
the patterns, with manual corrections for families such as complex
arithmetic and dot products. The selection is heuristic and can pick a
secondary loop. The peers check the arithmetic of the selected pattern.
They do not test GCC directives, diagnostics or whole-program behavior.

The shape describes the probe. It normalizes constants, lengths, layout
and signedness where modular arithmetic permits. For example, a short
group runs four adjacent operations per iteration. A fixed loop usually
runs 8,192 iterations. The induction sums and u32 broadcast use 1,024 to
keep picosecond measurements above zero. Complex operations count one
real and imaginary pair per iteration. Some additional probes come from
the broader GCC and LLVM survey and have no corresponding file here.

Build the Hirsel package in release mode and compile [the Rust peer](peer.rs)
with the same target CPU. Each binary accepts `list` to print kernel names
and suggested round counts. Run either with `ROUNDS KERNEL` to print the
name, integer picoseconds per logical element and a hexadecimal digest.
Compare digests at equal round counts. The driver varies input each round,
mixes a scalar result and a rotating sample, then hashes the complete
output buffer after timing. The input values keep checked conversions
within range. Run both binaries on the same core and alternate them.
