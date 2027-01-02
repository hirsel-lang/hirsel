# pretty

Owned Doc AST construction, width-aware layout rendering and module summary formatting over generated declarations.

Compares ordinary Hirsel against its Rust twin with default `HashMap` (`rust`) and FxHash (`rust-fx`), checking identical digests across every sample.

Rows: `pretty/default`.

Run `bash hirsel-perf/run --rows pretty` in a Linux x86-64 bundle with `rustc` and GNU Make.
