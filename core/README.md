# Core milestone corpus

These nine programs define the M1 runtime workloads.
Hirsel packages live under `programs/m1/<workload>/`. Each `main.hirsel` is the
idiomatic entry; `matched.hirsel`, where present, is the matched entry. Sources use
the canonical declarations in `core/` and the seed API in `std/`; shared fixture
I/O, explicit Capacity conversion and resource traces live in `programs/m1/support.hirsel`.
`programs/m1/manifest.json` maps packages, modules and exact dependencies for the
compiler; core's package is not listed there but derived from `core/core`,
as the bundle is. Each package uses `charge-v1`. Per-workload `DERIVATION.md`
contains the hand-check output and named-site charge calculation.

Each `corpus/m1/<workload>/SPEC.md` defines its algorithm, inputs, sizes, failure sites,
observable output and small hand check. `inputs/` holds the committed input fixtures;
`cases.json` selects the input and variant for each case. Exit codes are 0 for success,
2 for domain or I/O errors, 3 for Capacity and 4 for cancellation. Stderr is empty.
Cleanup events appear before the final `failure=` line. Resources close exactly once.
No depth limit, typed count-limit error, copy-on-write or shared mutex is part of M1.

The committed inputs came from an independent Python oracle that
used Python's JSON decoder, OrderedDict, complete BFS paths, value arrays and byte-origin
sets rather than the Rust storage implementations, and never ran Rust or Hirsel. That
oracle, its Rust output verifier, and the 61 golden `EXPECTED/` output sets were retired
(coverage now lives in `core/core/tests` and `core/std/tests`; see [`programs/m1/README.md`](programs/m1/README.md)).
Each SPEC states the derivation of every input and expected output by case family.
Checksums are unsigned sums of UTF-8 output bytes, without modulo reduction. They are
known-answer checks, not collision-resistant integrity checks. Small cases also show
full values, paths or pretty output. Arithmetic is checked in both of the Rust twins' profiles;
only the matched map's private hash uses explicit wrapping arithmetic.

The M1 comparison uses the frozen Rust workspace described by `twins/README.md`<!-- doc-ref: external -->
in the separate hirsel-benchmarks repository. Every workload has an idiomatic and a matched binary.
Shared `program.rs` supplies the same parsing, control flow and instrumentation;
layout-specific files supply the storage implementation. `files` deliberately has
identical twins, since three OS handles have no alternative payload layout. The
persistent map uses Arc; text uses task-local Rc. No counted storage is used in the
other idiomatic payloads. A named Capacity injection occurs before the named allocation
or commit. It models portable admission, not a host allocator OOM or a guess at future
canonical byte charges. Ordinary Rust allocation exhaustion remains environmental.

[`programs/m1/README.md`](programs/m1/README.md) records the retirement of the standalone
M1 corpus runner; active coverage lives in `core/core/tests` and `core/std/tests`.
The manifest includes nineteen entries (`support.hirsel` plus eighteen workload entries).
JSON's matched entry uses `std.json`
to size once and publish one closed indexed blob per document.
`files` shares one implementation across its two entries, as its Rust twins do.
The host outcome contract records the required mapping from `support.Error.exit.status`
to 2, 3 or 4. PROG-3 itself defines an error outcome and does not specify OS exit
status or error rendering; that mapping still needs driver support.

Matched rope and versions keep private slab indices and explicit edge counts in
one owning store. No index escapes the store, and roots are explicitly released
at the specified observation boundaries. Their fallible staging rolls back new
edges. The idiomatic variants use Rc and Arc and count reachable identities for
the same liveness observations. Every DERIVATION includes both representations'
charges and the independent small expected output.

JSON's `capacity` case selects the idiomatic preorder site; `capacity-blob`
selects the matched document reservation. Optional case `layouts` limit a case to the
named layouts, retaining sixteen JSON comparisons. The matched Rust publication
test additionally requires an exact reservation and no blob growth during writing.
The prior recorded JSON Rust measurements predate the sizing pass and need a refresh
before a runtime comparison; this source lane reports no new performance numbers.
