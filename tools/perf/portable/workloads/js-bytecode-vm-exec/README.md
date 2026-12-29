# JavaScript bytecode VM execution

This workload freezes 48 pure ES2023 scripts and 32 rejection cases from SplitMix64 seed `0x4a53564d`. Every source is at most 8 KiB. The valid corpus covers recursive tree walks, closure-heavy array pipelines, dense object and prototype lookup, `Map` and `Set` churn, JSON transforms, BigInt arithmetic, and string/regular-expression tokenization. The negative half contains 16 syntax errors and 16 deterministic step-budget rejections.

Hirsel uses the pinned `hirsel-lang/js` package at commit `b6205b8b33e24ced93f76f5461652a6e4df8dfd2`. The C peer uses `quickjs-ng/quickjs` v0.19.0 at commit `1be9d97be830a174ac53ff64fa3d819d264c62df` and is compiled with `cc -std=c11 -O3 -DNDEBUG -march=x86-64-v3`.

`make check` verifies source digests, exact canonical JSON completion values, and rejection tags for all 80 scripts. The `e2e` row times compile plus execution. The `vm` row compiles an immutable batch before the perf window and times only precompiled VM execution. Both rows exclude corpus construction, oracle hashing, process startup, and host I/O from the measured window.

## Receipts

Moving the pin from `11d0fb438471` to `b6205b8b33e2` lends tokens to the parser instead of cloning them, keeps the names every cell starts with in static storage, and makes `Map`, `Set`, `Math`, `JSON` and the other optional globals only for a program that mentions them. Thirteen interleaved runs of each program, pinned to an i9-13900 P-core, gave these medians per script:

| Row | Pin | Instructions | Against the old pin | Against quickjs-ng |
| --- | --- | ---: | ---: | ---: |
| `e2e` | old | 4,251,454 | | 8.44× |
| `e2e` | new | 1,833,918 | 0.431× | 3.64× |
| `vm` | old | 1,625,130 | | 9.04× |
| `vm` | new | 1,032,581 | 0.635× | 5.74× |

The box was busy, and the other thread of the core with it, so the cycle ratios are rougher: 0.44× and 0.66× against the old pin, 4.0× and 6.5× against quickjs-ng. All three programs gave the same digests. The peer reuses one context for every script, while Hirsel starts a new cell for each.
