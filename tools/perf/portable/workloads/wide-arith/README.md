# Wide and saturating arithmetic

Run `bash hirsel-perf/run --rows wide-arith` in a Linux x86-64 bundle with GCC, GNU Make and AVX2.
Each row runs on one thread with `perf_window` gating counters strictly around the kernel loop.

- `ceil-div-1e9`: wide `u64` multiply with ceiling division by constant `1_000_000_000`.
- `sat-gas`: saturating multiply and add `sat_add(sat_mul(gas, 10), 35_000)` across normal and
  overflowing inputs.
- `mul-div-1e18`: wide `u64` multiply divided by constant `1_000_000_000_000_000_000`, spanning both
  the trailing-zeros fast path (`hi < 2^18`) and the general wide-division path.
- `mixed`: dependent pipeline combining all three operations in one hot loop.

## Peer

`peer.c` implements the same operations in C17 with `unsigned __int128` and overflow builtins,
built with `gcc -O3 -DNDEBUG -march=x86-64-v3 -std=c17`.

## Oracle

Setup compares both engines in `check` mode against [`expected.txt`](expected.txt). Every measured
sample asserts identical `/ops` and `/digest` across Hirsel and C and pins the expected digest.
The laws in [`hirsel/laws.hirsel`](hirsel/laws.hirsel) check exact, remainder, wide and saturating
boundaries.
