# JSON Schema draft 2020-12 validation

Run `bash hirsel-perf/run --rows jsonschema-2020-validate` from an unpacked
portable bundle. Setup uses Cargo, rustc, GNU Make, tar, curl and sha256sum.
On the first build it downloads the two pinned source archives and locked
Cargo dependencies. The peer cache lives under
`$HOME/.cache/hirsel-bench-peers/jsonschema-2020-validate`.

The Hirsel side is [hirsel.ai/jsonschema](https://github.com/hirsel-lang/jsonschema/tree/d20355001572809167b58edb937f653641667c12)
at `d20355001572809167b58edb937f653641667c12`, bound from `package/jsonschema.hpkg` with
its closure. The corpus uses dependent and pattern properties, unique items,
conditional subschemas and annotations for unevaluated items and properties. The
sibling [jsonschema-validate](../jsonschema-validate/README.md) measures the same
library on schemas without them.

The reference is [Stranger6667/jsonschema 0.68.0](https://github.com/Stranger6667/jsonschema/tree/32e898ffe0aaede9665fcc51f64b24627fc09f12)
at `32e898ffe0aaede9665fcc51f64b24627fc09f12`. The harness uses edition 2024,
`-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`, with
arbitrary precision enabled and default features disabled. Hirsel also builds
in release mode for x86-64-v3.

## What setup checks

[corpus.rs](corpus.rs) uses SplitMix64 seed `0x4a535332` for 32 recursive
schemas and 256 instances per schema. Each group alternates 128 valid trees
with 128 trees mutated at the leaf. The schemas occupy 31,705 bytes and the
instances 12,821,692 bytes. Group zero always has 24 levels. Other groups
include single-resource dynamic anchors, conditionals and combinations of
`oneOf`, `anyOf`, `allOf`, `$defs` and references. Both engines must reject
all six documents in [invalid_schemas.jsonl](invalid_schemas.jsonl).

[suite.rs](suite.rs) selects 493 groups with 2,288 tests from the
[official suite](https://github.com/json-schema-org/JSON-Schema-Test-Suite/tree/e2a68a15cd490750fd6b95e604e4054d7d978d1f).
The peer's resolver links external resources and dynamic scopes to local JSON
Pointers offline. The linker sees schemas only. Setup checks the original
resource graph with Rust `validate` and `is_valid`, requires the linked Rust
verdict to match, then checks every linked case with Hirsel. This exercises
the linked graph on Hirsel. It does not measure a general URI resolver.

Both engines agree on all cases in this mode. There are 495 differences
from the suite's expected answers. Draft 2020-12 treats format as an
annotation by default, so 493 cases tagged for format assertion accept a
string the assertion would reject. Explicit format-assertion vocabularies
in this corpus exercise IPv4. Two optional cross-draft cases ask for
draft 7 or 2019-09 in an embedded resource. The pinned peer applies the
2020-12 keyword there. Generation checks both counts and refuses unexpected
differences.

[answers.txt](answers.txt) pins the input hashes, the ordered trace and each
row's digest. The trace contains 11,015 ASCII bits, one per compile outcome
and ordinary verdict. The last four bits record successful compilation of
the control schemas. The two cycles, a 48-link chain and a 4,096-item array
have a separate contract. Rust accepts the inputs and has no corresponding
budget API. Hirsel must return `Exceeded(Depth)` for the first three and
`Exceeded(Work)` for the fourth under depth 64 and work 1,024. An ordinary
violation, crash or missing refusal fails setup.

## Measurement

Both drivers parse inputs and reserve the output buffer before enabling
counters through the perf control and acknowledgment FIFOs. Startup, corpus
generation, JSON loading and parsing, and hashing are outside the window.

| Row | Work between enable and disable | Check after disable |
|---|---|---|
| compile | Build and retain 32 batches of 32 validators | Probe every retained validator |
| check | Check all 8,192 instances with 32 precompiled validators | Hash ordered verdicts |
| deep-ref | Check group zero eight times, 2,048 checks | Hash ordered verdicts |
| drop | Clear 1,024 previously compiled validators | Require an empty batch and hash the schema bytes |

The [raw readings](measurements.tsv) hold every sample that counts.
Measured on 30 December 2026 with the shared kit `3d4cddd588dd`, rustc 1.99.0 and
perf 7.0.14, library revision `d20355001572`. Both sides are x86-64-v3 release builds.
Counts are user-mode totals for one row, and each figure is the median of the samples
that count, taken in alternating order on pinned cores.

The hosts were shared, and a busy sibling thread shifts the ratios. A sample counts only
if the other thread of its core ran for at most 4% of the counted window, as the
distributed-cycles counter shows on Intel and the scheduler's run time on AMD. AMD windows
under 20 ms are judged over the whole process instead. All other samples were dropped.

Ratios divide Hirsel by Rust. *Before* is the cycle ratio of the validator this workload
used until now, from the same runs. A/A divides two halves of the Hirsel samples, and the
last column counts the samples of Hirsel and Rust.

Intel Core i9-13900, performance cores (158 of 417 samples dropped):

| Row | Hirsel cycles | Rust cycles | Ratio | Before | Hirsel instructions | Rust instructions | Ratio | A/A | Samples |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| compile | 75,416,272 | 180,328,466 | 0.42 | 0.65 | 231,992,972 | 359,825,640 | 0.64 | 0.997 | 40, 13 |
| check | 92,020,565 | 90,476,612 | 1.02 | 1.10 | 429,058,904 | 290,973,896 | 1.47 | 0.994 | 31, 10 |
| deep-ref | 46,240,159 | 43,470,888 | 1.06 | 1.11 | 233,792,098 | 168,566,966 | 1.39 | 1.003 | 49, 16 |
| drop | 9,107,212 | 23,863,806 | 0.38 | 1.07 | 6,622,200 | 55,184,528 | 0.12 | 1.023 | 23, 14 |

AMD EPYC 7401P (1105 of 1384 samples dropped):

| Row | Hirsel cycles | Rust cycles | Ratio | Before | Hirsel instructions | Rust instructions | Ratio | A/A | Samples |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| compile | 142,445,564 | 342,213,218 | 0.42 | 0.60 | 231,993,837 | 359,636,084 | 0.65 | 1.010 | 47, 21 |
| check | 164,135,097 | 142,841,202 | 1.15 | 1.28 | 429,059,758 | 290,971,360 | 1.47 | 1.004 | 42, 14 |
| deep-ref | 86,097,307 | 81,049,099 | 1.06 | 1.15 | 233,792,899 | 168,446,262 | 1.39 | 0.990 | 21, 19 |
| drop | 8,157,092 | 32,869,872 | 0.25 | 0.82 | 6,623,175 | 55,185,936 | 0.12 | 1.016 | 40, 18 |

## Where the time goes

The peer times `is_valid`, which gives a verdict and no reason. The Hirsel rows time its
counterpart `conforms`. It loops over each object once and notes where every name that a
subschema asks for stands, so `allOf`, `anyOf`, references and conditionals read a member's
place instead of searching for it again. On the way it refuses duplicate names and charges
the work budget. Setup and the package tests require `conforms` and `check` to agree on
every case that does not assert a format, and on every bound.

A compiled schema is a few flat tables. That is why `drop` frees little and why `compile`
takes less than half the cycles of the peer.

On Intel `hirsel.ai/regex` takes 9% of the instructions of `check` and 11% of those of
`deep-ref`, nearly all in its automaton loop.
