# interp

Tokenizer, recursive-descent parser and tree-walking evaluator with lexical map scopes, functions, lists and strings.

Compares ordinary Hirsel against its Rust twin with default `HashMap` (`rust`) and FxHash (`rust-fx`), checking identical digests across every sample.

Rows: `interp/default`.

Run `bash hirsel-perf/run --rows interp` in a Linux x86-64 bundle with `rustc` and GNU Make.
