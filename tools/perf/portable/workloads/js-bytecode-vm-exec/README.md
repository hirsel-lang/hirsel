# JavaScript bytecode VM execution

This workload freezes 48 pure ES2023 scripts and 32 rejection cases from SplitMix64 seed `0x4a53564d`. Every source is at most 8 KiB. The valid corpus covers recursive tree walks, closure-heavy array pipelines, dense object and prototype lookup, `Map` and `Set` churn, JSON transforms, BigInt arithmetic, and string/regular-expression tokenization. The negative half contains 16 syntax errors and 16 deterministic step-budget rejections.

Hirsel uses the pinned `hirsel-lang/js` package at commit `11d0fb4384715e8f150c2a3ced4515dd8f540764`. The C peer uses `quickjs-ng/quickjs` v0.19.0 at commit `1be9d97be830a174ac53ff64fa3d819d264c62df` and is compiled with `cc -std=c11 -O3 -DNDEBUG -march=x86-64-v3`.

`make check` verifies source digests, exact canonical JSON completion values, and rejection tags for all 80 scripts. The `e2e` row times compile plus execution. The `vm` row compiles an immutable batch before the perf window and times only precompiled VM execution. Both rows exclude corpus construction, oracle hashing, process startup, and host I/O from the measured window.
