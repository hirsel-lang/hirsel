# JSON Schema draft 2020-12 validation

Run `bash hirsel-perf/run --rows jsonschema-2020-validate` from an unpacked
portable bundle. Setup uses Cargo, rustc, GNU Make, tar, curl and sha256sum.
On the first build it downloads the two pinned source archives and locked
Cargo dependencies. The peer cache lives under
`$HOME/.cache/hirsel-bench-peers/jsonschema-2020-validate`.

The pure Hirsel implementation adapts
[hirsel-lang/jsonschema](https://github.com/hirsel-lang/jsonschema/tree/50f71dde231d9f1710055ac28683b17aa6ca033b)
at `50f71dde231d9f1710055ac28683b17aa6ca033b`. The JS rule numbers refer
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

The [raw readings](measurements.tsv) were collected on 2026-12-29 using
the manifest setup and engine commands under `HOME=/home/ops`. Both release
images were built on bazelbox-03 with the shared kit
`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1` and rustc 1.99.0.
The binary SHA-256 values were
`eb3b5a5f31341bd79911c26ff6a019427c520c226f7a8a672b472264a9c39c4a` (Hirsel)
and `cae619ea428ab29695fad2fdb5492721706fbc1f83e7b87690c2ec4edf355f35` (peer).

The scored run used bazelbox-05, an Intel Core i9-13900, Linux 7.0.0-22
and perf 7.0.14. CPU 14 and sibling 15 were idle before the run. Only CPU
14 was allowed in the measurement scope under `hirsel_perf.slice`. Load1
was 5.69 at the start and 6.11 at the end. Sibling 15 accrued two system
ticks during the run. The governor was `performance`. An exit trap restored
`powersave` and removed the timing directory. All four events ran at 100%
on cpu_core with cpu_atom reporting `<not counted>`. Instructions and cycles
are user-mode counts. Branch and cache misses include kernel activity.

For each row one warmup pair preceded five pairs in alternating order.
Each engine's median is the total per row. Ratios divide Hirsel by Rust.

| Row | Hirsel cycles | Rust cycles | Ratio | Hirsel instructions | Rust instructions | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| compile | 71,414,274 | 178,483,521 | 0.400 | 208,605,198 | 359,811,315 | 0.580 |
| check | 551,183,142 | 108,025,436 | 5.102 | 2,214,838,909 | 291,027,877 | 7.610 |
| deep-ref | 269,796,368 | 46,283,868 | 5.829 | 1,148,953,802 | 169,075,026 | 6.796 |
| drop | 17,144,617 | 28,698,896 | 0.597 | 16,003,367 | 55,185,758 | 0.290 |

## Assembly and counters

The whole-process Hirsel profiles included JSON parsing and reported degraded
quality. A separate FIFO-controlled `perf record` on bazelbox-03 CPU 14
sampled only the kernels. The short runs locate code for disassembly and
cannot give precise time shares. Addresses below are offsets in the measured
ELF images.

* **Check and deep references.** Hirsel's `check` calls `scan` at `0x2142f9`
  before `apply` at `0x2143a6`. It checks duplicate keys and decimal exponents,
  charges work and can construct a JSON Pointer for the first error. Of 124
  check samples, 18 were in `repeats`. Of 61 deep samples, 12 were in
  `check_members`. The latter calls `searches` at `0x248c91` and `apply` at
  `0x248d38`. The peer uses a specialized `SmallPropertiesWithRequired2Validator`
  with `memcmp` calls at `0x255b8e` and `0x255c6e`. Its recursive reference
  path can jump to `memoized_is_valid` at `0x23708c`. Hirsel incurred 2.48×
  and 1.87× the branch misses for check and deep-ref, with 0.125× and
  0.083× the cache misses. The additional executed instructions and branch
  misses stand out in both validation rows.
* **Compile and drop.** Hirsel calls `scan` then `build` at `0x216948` and
  `0x216987`. Rust hashes a node cache key at `0x1a35ec`. During destruction
  Hirsel releases lists of patterns and nodes at `0x215086` and `0x215092`.
  Rust's validator drop uses atomic decrements at `0x1b6d0b` and `0x1b6d1a`.
  Hirsel had 1.39× the cache misses during compilation and 1.82× during
  drop. Drop took 6.83 ms versus 5.65 ms despite fewer user cycles. Wall
  time includes kernel work. This row provides no evidence of a wall-time
  win.

### Isolated compiler issue

In the duplicate-key scan, `repeats` branches on the remaining byte count to
load a word or a byte. At `0x22357a` it also saves that condition with
`setae`, then tests it and selects the stride with `cmovne` at `0x223532`.
The [standalone loop](../../../mine/veins/x64-load-width-stride/main.hirsel)
has the same branch and cursor choice, with samples on both `setae` and
the `test` preceding `cmovne`. GCC 15.2 puts an immediate add of eight or one in the corresponding
load arm. This is a branch that chooses the load width and can advance the
cursor there. The arithmetic choices in `x64-condition-retested` have no
such load branch.

The [baseline](../../../mine/veins/x64-load-width-stride/baseline.hdata)
uses seven alternating pairs at each of 10,003, 3,010,003 and 6,010,003
iterations on CPU 14. Both sides hash the same prefixes of length 1 through
64. All outputs matched. Swapping the first two bytes changed the first
output from `10174151768546910722` to `9390263466866505501`. Subtracting
the low median from the high median gives 2.118× the cycles and
1.729× the instructions of the C twin on bazelbox-05. The isolated loop
accounts for only part of the end-to-end difference.
