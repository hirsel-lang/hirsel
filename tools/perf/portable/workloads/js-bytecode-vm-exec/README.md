# JavaScript bytecode VM execution

This workload freezes 48 pure ES2023 scripts and 32 rejection cases from SplitMix64 seed `0x4a53564d`. Every source is at most 8 KiB. The valid corpus covers recursive tree walks, closure-heavy array pipelines, dense object and prototype lookup, `Map` and `Set` churn, JSON transforms, BigInt arithmetic, and string/regular-expression tokenization. The negative half contains 16 syntax errors and 16 deterministic step-budget rejections.

Hirsel uses the pinned `hirsel-lang/js` package at commit `f87064115649c983d6a8e94341d556d54ece8fb4`. The C peer uses `quickjs-ng/quickjs` v0.19.0 at commit `1be9d97be830a174ac53ff64fa3d819d264c62df` and is compiled with `cc -std=c11 -O3 -DNDEBUG -march=x86-64-v3`.

`make check` verifies source digests, exact canonical JSON completion values, and rejection tags for all 80 scripts. The `e2e` row times compile plus execution. The `vm` row compiles an immutable batch before the perf window and times only precompiled VM execution. Both rows exclude corpus construction, oracle hashing, process startup, and host I/O from the measured window.

## Receipts

Moving the pin from `eb814b453284` to `f87064115649` calls the callback of an array method again in the frame it just left, takes short joins, keyed reads and iterator steps without a round through the driver, finds what closes each `(` in one pass instead of one scan per possible arrow function, and compiles the syntax tree without copying its nodes. Twelve interleaved runs of each program, pinned to an i9-13900 P-core, gave these medians per script:

| Row | Pin | Instructions | Against the old pin | Against quickjs-ng | Cycles against the old pin | Cycles against quickjs-ng |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `e2e` | old | 1,317,833 | | 2.51× | | 2.60× |
| `e2e` | new | 1,095,590 | 0.831× | 2.09× | 0.83× | 2.17× |
| `vm` | old | 734,010 | | 3.88× | | 4.60× |
| `vm` | new | 599,545 | 0.817× | 3.17× | 0.84× | 3.85× |

All three programs gave the same digests. The box was shared with other work, so the cycle ratios are rougher than the instruction ratios. Steps, charged bytes, and poll counts did not change.

Moving the pin from `8ad91830c5bd` to `eb814b453284` starts a cell from an image of the builtins that is worked out at compile time, lets a program constant or property name remember its string instead of hashing it at each use, and lends the arguments of a call instead of copying them. Eighteen interleaved runs of each program, pinned to an i9-13900 P-core, gave these medians per script:

| Row | Pin | Instructions | Against the old pin | Against quickjs-ng | Cycles against the old pin | Cycles against quickjs-ng |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `e2e` | old | 1,479,982 | | 2.82× | | 2.99× |
| `e2e` | new | 1,318,140 | 0.891× | 2.51× | 0.90× | 2.68× |
| `vm` | old | 895,254 | | 4.73× | | 5.71× |
| `vm` | new | 734,016 | 0.820× | 3.88× | 0.81× | 4.59× |

All three programs gave the same digests. The box was shared with other work, so the cycle ratios are rougher than the instruction ratios. Steps, charged bytes, and poll counts did not change.

Moving the pin from `b6205b8b33e2` to `8ad91830c5bd` makes a token say where its text is instead of holding a copy of it, turns the names and arities of the built-in classes into tables computed at compile time, and finds the properties of a small object by a scan instead of a map. Thirteen interleaved runs of each program, pinned to an i9-13900 P-core, gave these medians per script:

| Row | Pin | Instructions | Against the old pin | Against quickjs-ng | Cycles against the old pin | Cycles against quickjs-ng |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `e2e` | old | 1,833,918 | | 3.50× | | 3.67× |
| `e2e` | new | 1,479,222 | 0.807× | 2.82× | 0.81× | 3.00× |
| `vm` | old | 1,032,583 | | 5.47× | | 6.30× |
| `vm` | new | 895,207 | 0.867× | 4.74× | 0.85× | 5.34× |

All three programs gave the same digests. This build of the peer takes 524,488 and 188,722 instructions, 4% and 5% more than the one behind the table below, so compare the peer columns only within a table.

Moving the pin from `11d0fb438471` to `b6205b8b33e2` lends tokens to the parser instead of cloning them, keeps the names every cell starts with in static storage, and makes `Map`, `Set`, `Math`, `JSON` and the other optional globals only for a program that mentions them. Thirteen interleaved runs of each program, pinned to an i9-13900 P-core, gave these medians per script:

| Row | Pin | Instructions | Against the old pin | Against quickjs-ng |
| --- | --- | ---: | ---: | ---: |
| `e2e` | old | 4,251,454 | | 8.44× |
| `e2e` | new | 1,833,918 | 0.431× | 3.64× |
| `vm` | old | 1,625,130 | | 9.04× |
| `vm` | new | 1,032,581 | 0.635× | 5.74× |

The box was busy, and the other thread of the core with it, so the cycle ratios are rougher: 0.44× and 0.66× against the old pin, 4.0× and 6.5× against quickjs-ng. All three programs gave the same digests. The peer reuses one context for every script, while Hirsel starts a new cell for each.
