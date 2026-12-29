# Primes Drag Race

This workload implements the `algorithm=base,faithful=yes` contract from the
[Primes Drag Race](https://github.com/PlummersSoftwareLLC/Primes/tree/drag-race)
`drag-race` branch. Every pass allocates and initializes a fresh dynamic sieve,
stores odd candidates only, searches odd factors from 3 through the square-root
bound, and clears from `factor * factor` by `2 * factor`. It measures packed
`bits=1` and byte `bits=8` storage, with one and four worker threads.

The fixed-pass rows are deterministic and require exact parity for the prime
count, prime sum, and digest across Hirsel, C17, C++20, and Rust. The package
binary also supports the standard five-second semicolon output with `--all`.

Run one row with `bash hirsel-perf/run --measure --rows primes-drag-race/fixed-bits1-1t`.
