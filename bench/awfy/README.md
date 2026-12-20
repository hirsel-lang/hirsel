# Are We Fast Yet

This directory contains native Hirsel and Goose ports of all 14 AWFY workloads.
The suite's reference inputs, verification values and standard inner iteration
counts come from AWFY revision `f35aed0a61171594804a44efe9d75f1f35360700`.
Rust uses the complete community port in Resid revision
`0ab89f373829776d3ea285bfb25f3f1505d7be35`. The Goose compiler is
`d5ae5bbda990923fa4129f969c7f853c20d4d1e6`, the LangArena comparison pin.
[AWFY source](https://github.com/smarr/are-we-fast-yet/tree/f35aed0a61171594804a44efe9d75f1f35360700) ·
[Resid Rust port](https://github.com/larrydewey/Resid/tree/0ab89f373829776d3ea285bfb25f3f1505d7be35/bench/v2/t1-awfy/rust) ·
[Goose](https://github.com/aardappel/goose/tree/d5ae5bbda990923fa4129f969c7f853c20d4d1e6)

The ports follow the AWFY JavaScript algorithms. Richards and DeltaBlue use
variants for task and constraint dispatch. Graph links use indices into the
run's owning collections. Havlak keeps the suite's bucket dictionary and
predecessor sets, and both Hirsel variants recurse in the DFS as upstream does.
Goose uses pools for data whose lifetime spans the traversal. Json
builds a tree with the suite's parser and object hash index. The build extracts
the RAP document directly from upstream. CD uses the suite's red-black tree and
voxel traversal. Hirsel uses fdlibm's medium-range trigonometric kernels over
its floating-point API. Resid uses Rust's `VecDeque` for DeltaBlue and Havlak
work lists and `HashMap` for Havlak's block numbering. These collection choices
are part of the comparison.
[AWFY guidelines](https://github.com/smarr/are-we-fast-yet/blob/f35aed0a61171594804a44efe9d75f1f35360700/docs/guidelines.md) ·
[Third-party notices](NOTICES.md)

## Build and sample

`hirsel-perf` owns these rows (`tools/perf/runners/awfy.hirsel`, operated through
[deploy/perf-board](../../deploy/perf-board/install.sh)). The nightly flight samples them on
its leased i9 shard; an ad hoc run takes a row prefix:

```sh
hirsel-perf "--hirsel-exec=exec.policy PROFILES" run awfy
hirsel-perf "--hirsel-exec=exec.policy PROFILES" run awfy --rows awfy/Mandelbrot
```

`hirsel-perf kit awfy --source CHECKOUT --out KIT` builds the Hirsel harness (`awfy-harness`),
which the perf-budget workflow gates on `.text` growth. The AWFY, Resid and Goose comparison
harnesses at their pinned revisions are not built natively, so these rows report unavailable.

Each AWFY execution selects one benchmark by name and takes an outer iteration
count and an inner size. A sample runs one outer iteration at the size in
`rebench.conf`. For fixed-input workloads the sampler also supplies the
reference data to all three ports as a fourth argument. Queens reads a
cyclic sequence of board sizes, with one digit per search and ten searches
per inner iteration. The board uses `88888888`. The other numeric workloads
read comma-separated values, one per inner iteration. Json and JsonPool
receive the upstream RAP document as text.

No AWFY image is timed until it passes the answer controls. Every sampler runs
them on the exact files it is about to time, after selecting rows and sides and
before the first sample, outside any timing lock it takes. A selection controls each
image it touches across every row that image serves, so a pool/index image is
checked on its original-workload rows as well as on `JsonPool` and
`StoragePool`. Each image runs once at every size in upstream `test.conf` and
must print its verified answer. Each image must also refuse at least one input:
a size with no known answer (Mandelbrot, NBody, CD, Havlak) or an input whose
answer differs from the pinned one (Bounce, Permute, Sieve, Storage, Towers).
A refusal is exit 1, without a crash or a usage error, and Goose and Rust must
also print their verification failure. Any failed check refuses the whole run
before its first sample. Hello is not controlled because
it has no answer to check.

The build does not run these checks. It may leave a failing image on disk, but
no sampler admits it: the native AWFY runner runs the controls at measurement time, from
the kit's `upstream/test.conf`, on every image a selection touches, and refuses a kit
without it. LangArena rows are outside these controls.

The runtime sample counts process-tree user instructions and
takes peak RSS from GNU time. The startup sample measures monotonic elapsed time
from the spawn request to the first line confirming the work. For Hello that
line is the greeting. For AWFY it follows one complete checked outer iteration.
GNU strip reports the size of the full executable after stripping. AWFY tasks
share one suite binary per language. The Hirsel harnesses reach each workload's entry through a
function value, as Rust's harness calls a separate function per benchmark, so
no workload is compiled into the dispatcher and rows do not share register
allocation. Each Hello uses a separate binary.

## Original AWFY size board

The `awfy/size` row verifies the same 14 names, inputs and expected results on all three
harnesses, then uses GNU `strip --strip-all -R .comment` on each complete executable.
Report one Hirsel/Rust ratio and one Hirsel/Goose ratio for the harnesses. Each ratio uses a
single pair of binaries. A per-row size geomean requires separately built, matched
standalone executables. Report pool and index variants separately.

## Matched document pools

The separate Hirsel and Goose pool harnesses accept `JsonPool` and `StoragePool`. Both use
one document owner per inner iteration. Their append-only collections hold
fixed-size descriptors and typed, one-based links. Links never leave the
document's construction and verification, and collection indexing checks
bounds. Storage reserves each node's descriptor and contiguous run of child
slots before descending. Json preserves the AWFY parser and object hash
index. It stores unescaped text and number spans as input offsets and puts
only decoded strings in a shared byte buffer.

The pool cases are sampled at the same AWFY
sizes. Each Hirsel and Goose run must report `verified checksum=156` for
Json and `verified checksum=5461` for Storage. These are the AWFY reference
operations length and tree node count. The Rust denominator uses the
matched ports pinned in `bench/perf-canary/BUCK` (`bench/awfy/hello.rs` and `bench/awfy/pool-ports/rust/*.rs` at `1163d25ed7fd1151459fc48aa21dac0392a6eb7f`), compiled separately from the original
Resid harness. Do not use original `Json` or `Storage` as pool denominators.

The `pool/` rows sample them: `hirsel-perf run pool`.

To test the MEM-32 reopen condition, rebuild the same Hirsel harness with
the toolchain that meets the MEM-32 targets. Reuse the first
Goose and Rust samples as denominators. Compare Hirsel/Goose for each workload
against the 1.5× threshold in [MEM-32's reopen rule](../../docs/spec/memory.md#memory-model-settled).

## LangArena

Use the upstream Rust and Goose release suite binaries from LangArena revision
`3c9f84ddaeec834c0631747cb789e8cfd602f993` and Goose revision
`d5ae5bbda990923fa4129f969c7f853c20d4d1e6`. The `arena/` rows
(`tools/perf/runners/arena.hirsel`) sample the standard Hirsel group entry points with the
same configuration: `hirsel-perf run arena`.

The startup configuration keeps every upstream input and sets one iteration
and zero warmup iterations. The Rust run supplies each first-iteration
checksum. Each sampled binary must confirm that checksum. Rust and Goose use
their full LangArena suite executables. Each Hirsel group uses its existing
standalone executable and root limit.

## Scheduled measurements

The controller runs AWFY, Size, LangArena, Structures and Compile on separate
reservations. `hirsel-perf plan` lists the shards and `hirsel-perf status` their state; see
[deploy/perf-board](../../deploy/perf-board/install.sh).

## Row boundaries

| Row | Metric boundary and qualification |
| --- | --- |
| LangArena dev compile | Whole-suite Cranelift, Cargo dev and Goose debug C build/link. The one-iteration Spectralnorm checksum is 1,051,192,944 cold and 1,051,192,945 after a one-body edit. Hirsel starts with a published product and reports the combined app and library unit count and object writes to the published store. Goose rebuilds the suite on the edit. |
| LangArena check | The same staged application and edit, with dedicated check stores. Hirsel must check application bodies and accept the entry and source manifest. Cargo must produce fresh application metadata. Goose checks the suite and its imports in full on both passes. |
| LangArena release compile | Whole-suite LLVM, Cargo release and Goose emission plus Clang compile/link, with the same Spectralnorm oracles. |
| AWFY original-14 release compile | Original harness only, with the board's LLVM and Goose/Clang flags and an isolated dependency-free Cargo package for the Rust port. Each executable must pass all 14 reference workloads. The edit adds an exact `board-edit` marker to the verified-success line. |
| Peak RSS | Whole-process peak in KiB from the verified runtime samples. The suite ratios cover 14/14, 8/8 and 50/50 pairs for each peer. The aggregate geomean uses all 72 underlying ratios once per peer. Missing or censored pairs reduce coverage and withhold that peer's aggregate. |
| Checkbox memory | Fresh private stores with the same verified seed and 64 live connections per arm. Each subscription mode reports live `smaps_rollup` RSS minus the server's startup idle RSS, read before any session opens, plus process `VmHWM`, all in bytes. Rust is the server peer. |
| AWFY image size | Bytes after GNU `strip --strip-all -R .comment` on a disposable copy of each verified original-14 harness. There is one image per peer. |
| Units A1 | Hirsel/Tokio passing offered ceilings, measured goodput and scheduled-arrival latency by filesystem, population and SHA-256 backend. Matched offers separately compare CPU µs per verified turn and latency with the same offered rate and qualified sync grouping. |
| Units regimes | Hirsel/Tokio work rates and relative width-1 speedups at each verified case, grain and worker width. Checkbox has native grain. Arc and Checkbox expose one runnable unit. |

Compile and check receipts include the command, dedicated cache mode, active
PMU counters, elapsed seconds and peak RSS. The edited Hirsel and Cargo arms
reuse their own cold application state. Cargo primes dependencies before
measurement and clears application artifacts. Goose performs a full build
or check for the edit.

## Qualify a change

`hirsel-perf qualify --rows awfy/List --windows 3` reruns a selection on the leased
measurement path, paired against its base, and records the verdict in the ledger.
`hirsel-perf compare BASE HEAD` compares the verified observations of two commits:
instructions and other integer costs fail past the widened gate `200 * head > 201 * base`.
`hirsel-perf inspect history awfy/Mandelbrot` prints a row's accepted observations by commit.
Each command exits nonzero on a negative verdict, and `--json` output tells an invalid
request, an unavailable measurement, a producer failure and a regression apart.

### Compare ELF size

`core/programs/elf_census` reads two ELF64 images and prints the file,
section, relocation and unwind bytes, the bytes outside sections, and the
largest section and sized-symbol deltas. Paths are relative to the working
directory:

```sh
hirsel run core/programs/elf_census -- diff BASELINE CANDIDATE \
  --text-budget-pct 2 --file-budget-pct 0 --max-bytes 514720 [--json]
```

It exits 1 when `.text` grows past its budget, the file grows past its budget
or the candidate exceeds `--max-bytes`. Pass unstripped images for symbol
deltas, or `strip --strip-all -R .comment` copies for the shipping size.
`elf-census census IMAGE` prints one image's census and its `.build-id`
debug-sidecar path.
