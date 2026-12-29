# JSON Schema draft 2020-12 validation

Run `bash hirsel-perf/run --rows jsonschema-2020-validate` from an unpacked
portable bundle. Setup uses Cargo, rustc, GNU Make, tar, curl and sha256sum.
On the first build it downloads the two pinned source archives and locked
Cargo dependencies. The peer cache lives under
`$HOME/.cache/hirsel-bench-peers/jsonschema-2020-validate`.

The pure Hirsel implementation adapts
[hirsel-lang/jsonschema](https://github.com/hirsel-lang/jsonschema/tree/01fde2f1db5cf52228e6337797b1d49c2456c558)
at `01fde2f1db5cf52228e6337797b1d49c2456c558`. The JS rule numbers refer
to that revision's design. This workload extends its validator for the frozen
corpus, including dependent and pattern properties, unique items, conditional
subschemas and annotations for unevaluated items and properties. The sibling
[jsonschema-validate](../jsonschema-validate/README.md) measures the published
library on its own corpus.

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

The [raw readings](measurements.tsv) were collected on 2026-12-29 on
bazelbox-05, an Intel Core i9-13900 with Linux 7.0.0-22 and perf 7.0.14,
using the shared kit `243a7f4e4a1d` and rustc 1.99.0. The binary SHA-256
values were
`654d9b635635838dcbf6da66a76fedb1bc19c8abc98ddf1a08f282159bf38bac` (Hirsel)
and `cae619ea428ab29695fad2fdb5492721706fbc1f83e7b87690c2ec4edf355f35` (peer).

Both engines ran on CPU 10, a performance core. The box was shared: load1
was 3.5 at the start and 3.4 at the end, the sibling was not reserved and the
governor was `powersave`. Read the cycle ratios as paired comparisons and
the instruction counts as the stable figure. Both hardware events ran at
100% on cpu_core. Instructions and cycles are user-mode counts. Branch and
cache misses include kernel activity.

For each row one warmup pair preceded five pairs in alternating order.
Each engine's median is the total per row. Ratios divide Hirsel by Rust.

| Row | Hirsel cycles | Rust cycles | Ratio | Hirsel instructions | Rust instructions | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| compile | 124,403,211 | 179,010,845 | 0.695 | 355,734,370 | 359,828,157 | 0.989 |
| check | 103,012,551 | 89,875,285 | 1.146 | 498,907,482 | 291,004,858 | 1.714 |
| deep-ref | 49,585,551 | 43,794,168 | 1.132 | 260,339,613 | 169,360,955 | 1.537 |
| drop | 27,592,643 | 25,965,482 | 1.063 | 24,054,983 | 55,183,883 | 0.436 |

## Where the time goes

Compilation does more work so that a check can do less. For each object
schema it records the order of its named members, which are required, and
whether a whole branch accepts any value of one type. Small name sets
compare bytes in place of hashing, and patterns of the form `^literal`
compare a prefix.

The peer times `is_valid`, which gives a verdict and no reason. The Hirsel
rows time its counterpart `conforms`, in [judge.hirsel](hirsel/judge.hirsel).
It visits each value once with its subschema, and on the way refuses
duplicate names and oversized decimal exponents and charges the work budget.
A value it cannot settle goes to `check`, which reads the instance first,
then evaluates it and gives the path and reason of the first violation.
Setup and the package tests require both to agree on every case that does not
assert a format, and on every bound.

Timing `check` in these rows cost 1.84 times the instructions in `check` and
1.86 times in `deep-ref`. Samples taken only between enable and disable now
put 36% of the `check` row in the object member pass and 8% in the pattern
automaton.

### Isolated compiler issue

An earlier duplicate-name scan here, `repeats`, branched on the remaining
byte count to load a word or a byte, saved that condition with `setae`, then
tested it again and selected the stride with `cmovne`. The
[standalone loop](../../../mine/veins/x64-load-width-stride/main.hirsel)
keeps that branch and cursor choice. GCC 15.2 puts an immediate add of eight
or one in the corresponding load arm. The arithmetic choices in
`x64-condition-retested` have no such load branch.

The [baseline](../../../mine/veins/x64-load-width-stride/baseline.hdata)
uses seven alternating pairs at each of 10,003, 3,010,003 and 6,010,003
iterations on CPU 14. Both sides hash the same prefixes of length 1 through
64. All outputs matched. Swapping the first two bytes changed the first
output from `10174151768546910722` to `9390263466866505501`. Subtracting
the low median from the high median gives 2.118× the cycles and
1.729× the instructions of the C twin on bazelbox-05.
