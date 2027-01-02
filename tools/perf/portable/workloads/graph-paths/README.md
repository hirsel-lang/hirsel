# graph-paths

Graph construction, connected-component analysis and multi-source Dijkstra shortest paths with zone penalties and path tracing.

Compares ordinary Hirsel against its Rust twin with default `HashMap` (`rust`) and FxHash (`rust-fx`), checking identical digests across every sample.

Rows: `graph-paths/default`.

Run `bash hirsel-perf/run --rows graph-paths` in a Linux x86-64 bundle with `rustc` and GNU Make.
