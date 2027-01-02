# natural

Three ordinary whole programs written with owned records, string-keyed maps, nested lists and boxed ASTs: access-log aggregation (`weblog`), expression parsing and algebraic simplification (`exprs`), and inverted-index construction and lookup (`index`).

Compares ordinary Hirsel against its Rust twin with default `HashMap` (`rust`) and FxHash (`rust-fx`), checking identical digests across every sample.

Rows: `natural/weblog`, `natural/exprs`, `natural/index`.

Run `bash hirsel-perf/run --rows natural` in a Linux x86-64 bundle with `rustc` and GNU Make.
