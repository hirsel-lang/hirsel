# eventlog

Multi-stage event log parsing, service-table join, per-key latency/error aggregation and sorted text report generation.

Compares ordinary Hirsel against its Rust twin with default `HashMap` (`rust`) and FxHash (`rust-fx`), checking identical digests across every sample.

Rows: `eventlog/default`.

Run `bash hirsel-perf/run --rows eventlog` in a Linux x86-64 bundle with `rustc` and GNU Make.
