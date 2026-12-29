# Unicode normalization, case folding and UTF-8 repair

The Hirsel driver calls `std.string.push_normalized`, `std.string.push_case_fold`, `std.string.eq_ignore_case`, `std.utf8.validate` and `std.utf8.lossy`. The peer uses unicode-normalization 0.1.26 at `16c9597b73ec5b6b8ed55f4249a5ac854892544c` and Rust's `str::from_utf8` and `String::from_utf8_lossy`. The crate has no case-fold API. For that row the Rust driver looks up each scalar in a table built from Unicode 18.0.0 CaseFolding.txt entries C and F, which define default full folding.

## Corpus and checks

The portable setup runs `make check` in the build directory. It verifies the SHA-256 digests of both official Unicode files and both generated inputs. SplitMix64 starts at `0x554e4f52`. Each of the six text families contributes 512 independent 4 KiB slices, giving 12 MiB in total. They cover ASCII, Western European text, combining marks in noncanonical order, Hangul syllables and jamo, compatibility characters and full case expansions. Another 32,768 independent 64-byte inputs cover overlongs, surrogates, stray or invalid continuation bytes and truncated three- and four-byte sequences.

The peer checks the NFC, NFD, NFKC and NFKD equations on all five columns of every one of the 20,171 NormalizationTest vectors. Both engines transform all 100,855 inputs and every generated text slice. Setup compares the full output files byte for byte, including case folds. Hirsel also checks caseless equality against each folded slice. For each malformed stream the comparison includes the first error offset, error length (zero for a truncated scalar) and exact U+FFFD replacement text.

## Measurement

Run `bash hirsel-perf/run --measure --rows std-unicode-norm-casefold` from the extracted bundle. Both engines target x86-64-v3. The peer builds with `rustc --edition 2018 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`. Each row reports time and counters per input byte.

NFC, NFD, NFKC and full folding reuse a 16 KiB output buffer. Validation and lossy decoding use the malformed corpus separately. Both lossy APIs return their own text, so the cost of producing that result is included. Startup, corpus loading, fold table construction, conformance checks, hashing and file I/O stay outside the kernel. A timed result guard accumulates lengths and boundary bytes or encoded validation errors. The portable runner checks that guard across engines.
