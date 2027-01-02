# JSON Schema 2020-12 validation

Run `bash hirsel-perf/run --rows jsonschema-validate` with the portable bundle.
The workload keeps `hirsel.ai/jsonschema`, `hirsel.ai/regex` and `hirsel.ai/unicode`
in `core/vendor` so their version requirements stay independent of the
toolchain distribution. To run the same package test as Linux CI from this directory, use
`hirsel test hirsel --frozen --package-store ../../../../../core/vendor`.

The peer is the Rust `jsonschema` crate 0.68.0 (MIT) with its locked dependencies.
Both drivers target x86-64-v3 and run on one thread.

[corpus.rs](peer/src/corpus.rs) generates four families from SplitMix64 seed
`0x4a535332`. [corpus.sha256](corpus.sha256) covers the files. Each family has
8 schemas, and each schema has 192 instances that conform and 64 with one flaw.

| Family | Schema |
| --- | --- |
| tree | A recursive syntax tree. Every node is a `oneOf` over 5 to 8 kinds told apart by a `const` member. |
| config | A service configuration with two cross-member rules built from `allOf`, `anyOf`, `not` and `const`, patterns, and open string maps. |
| orders | Batches of orders with nested `$ref` objects, closed members, enums and numeric bounds. |
| readings | 128 to 255 bounded numbers beside a tuple and an `anyOf`. |

| Row | Work in one pass |
| --- | --- |
| tree, config, orders, readings | Check the family's 1,536 conforming instances. |
| reject | Refuse the 2,048 flawed instances of all families, with the first error. |
| compile | Compile all 32 schemas and keep them. |
| drop | Drop the compiled schemas. |

Schemas and instances are parsed before the counter window. The generator fixes
each verdict: conforming instances must pass and flawed ones must fail. Every
timed sample checks the number accepted on both sides, so one wrong verdict in
either engine fails the row. Setup also requires both to refuse the malformed
schemas in [refuse.json](refuse.json). The library's own laws run the official
draft 2020-12 test suite.

## Where the contracts differ

Hirsel charges every check against a work bound and a depth of 64, compares
numbers as exact decimals, refuses an object that names a member twice and runs
patterns in time linear in the text. The error it returns holds a JSON Pointer
and a reason. The peer has no work bound, compares doubles and builds its error
message only when asked.

The corpus uses only keywords that both engines implement.

## Measurement

Measured on 30 December 2026 with the shared kit `3d4cddd588dd`, rustc 1.99.0 and
perf 7.0.14, library revision `d20355001572`. Both sides are x86-64-v3 release builds.
Counts are user-mode totals for one row, and each figure is the median of the samples
that count, taken in alternating order on pinned cores. Each row makes 8 passes,
except `reject` with 1, `compile` with 25 and `drop` with 200.

The hosts were shared, and a busy sibling thread shifts the ratios. A sample counts only
if the other thread of its core ran for at most 4% of the counted window, as the
distributed-cycles counter shows on Intel and the scheduler's run time on AMD. AMD windows
under 20 ms are judged over the whole process instead. All other samples were dropped.

Ratios divide Hirsel by Rust. *Before* is the cycle ratio of the validator this workload
used until now, from the same runs. A/A divides two halves of the Hirsel samples, and the
last column counts the samples of Hirsel and Rust.

Intel Core i9-13900, performance cores (494 of 927 samples dropped):

| Row | Hirsel cycles | Rust cycles | Ratio | Before | Hirsel instructions | Rust instructions | Ratio | A/A | Samples |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| tree | 63,917,990 | 85,739,402 | 0.75 | 0.79 | 307,275,644 | 163,338,812 | 1.88 | 1.001 | 31, 12 |
| config | 51,223,532 | 47,598,754 | 1.08 | 1.60 | 217,519,942 | 135,840,786 | 1.60 | 0.999 | 29, 18 |
| orders | 127,762,386 | 167,449,754 | 0.76 | 0.95 | 659,168,566 | 420,822,709 | 1.57 | 1.008 | 22, 11 |
| readings | 77,132,676 | 91,444,832 | 0.84 | 1.06 | 461,604,492 | 263,878,366 | 1.75 | 1.004 | 42, 25 |
| reject | 73,794,254 | 431,663,104 | 0.17 | 0.09 | 350,462,331 | 1,518,039,106 | 0.23 | 0.999 | 27, 10 |
| compile | 57,226,999 | 133,470,477 | 0.43 | 0.53 | 175,463,971 | 246,592,582 | 0.71 | 1.002 | 47, 13 |
| drop | 50,780,028 | 149,156,741 | 0.34 | 0.94 | 35,850,462 | 314,256,430 | 0.11 | 1.032 | 23, 19 |

AMD EPYC 7401P (1878 of 2283 samples dropped):

| Row | Hirsel cycles | Rust cycles | Ratio | Before | Hirsel instructions | Rust instructions | Ratio | A/A | Samples |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| tree | 116,209,417 | 127,860,198 | 0.91 | 1.02 | 307,276,464 | 163,373,550 | 1.88 | 1.003 | 27, 14 |
| config | 78,761,746 | 82,377,430 | 0.96 | 1.49 | 217,520,749 | 135,826,866 | 1.60 | 0.999 | 48, 22 |
| orders | 240,464,656 | 251,501,666 | 0.96 | 1.26 | 659,169,488 | 420,823,278 | 1.57 | 0.999 | 23, 12 |
| readings | 129,907,584 | 116,768,579 | 1.11 | 1.26 | 461,605,323 | 263,878,836 | 1.75 | 0.990 | 28, 13 |
| reject | 129,870,222 | 656,940,579 | 0.20 | 0.10 | 350,463,160 | 1,517,404,290 | 0.23 | 1.005 | 30, 10 |
| compile | 103,532,127 | 211,893,185 | 0.49 | 0.58 | 175,464,786 | 246,525,532 | 0.71 | 0.996 | 25, 13 |
| drop | 47,030,278 | 176,366,237 | 0.27 | 0.96 | 35,852,337 | 314,258,596 | 0.11 | 0.988 | 26, 9 |

The Hirsel rows time `check`, which gives the path and reason of the first violation. It
first runs the pass that only accepts, so a conforming instance costs one pass and a
flawed one costs two. That is what makes `reject` dearer than before. The peer's `reject`
row builds its error for each flawed instance.

`config` spends 21% of its instructions in the automaton loop of `hirsel.ai/regex`, the
largest single cost outside the validator.
