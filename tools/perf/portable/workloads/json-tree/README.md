# json-tree

Recursive JSON parser, owned tree transformation and printer over generated nested documents.

Compares ordinary Hirsel against its Rust twin with default `HashMap` (`rust`) and FxHash (`rust-fx`), checking identical digests across every sample.

Rows: `json-tree/roundtrip`.

Run `bash hirsel-perf/run --rows json-tree` in a Linux x86-64 bundle with `rustc` and GNU Make.
