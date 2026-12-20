# hirsel-core-ir

The Rust admission path reads canonical CoreIR bodies, packed closures,
annexes and release recipes. The verifier checks layout, ownership,
control flow and metering against the caller’s decode budget.

The launcher and admission tests use the text parser and the samples in
`samples/` to build fixtures. The binary wire format is defined in
`src/normal.rs` and `src/normal/wire.rs`.
