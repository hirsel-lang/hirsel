# Core & stdlib vs SOTA baselines

66 cases compare Hirsel's `core`/`std` against the strongest pure-Rust or C-backed
crate already in the root `Cargo.lock`. Each case runs as a child process per arm, with the
same corpus and the same fold over the outputs:

- `hirsel/`: the Hirsel arm (`core-std-hirsel`), built `--backend llvm --release --debug-lines on`
  by the pinned compiler, with its detached DWARF in the kit's `.hirsel-debug/`.
- The SOTA Rust arm (`core-std-sota`) is a frozen offline control at
  `1163d25ed7fd1151459fc48aa21dac0392a6eb7f` (pinned in `control.json` and
  `bench/http/controls.py`), built with cargo from vendored crates. CRC32C and the
  WebSocket mask are short inline Rust, as the audit specifies.
- `cases.json`: lists each case with its baseline, starting `iters`, target ratio, tradeoff tag
  and parity oracle.
- `corpora.py`: writes the corpus files into the kit. `fixtures/crypto.json` holds the signature
  and key fixtures.
- Regime rows (`case` and `fixture` keys) rerun an existing checksum case from their own
  `regimes/<name>` directory: gzip inflate at 1 KiB, 1 MB and incompressible 64 KiB, and HTTP/1
  heads with one or 48 fields. The gzip and zstd decode rows report the compressed size as
  `RESULT extra`.

Every case prints `READY`, waits on a gate byte, runs `iters` iterations, prints `DONE <ns>`, and
ends with `RESULT <iters> <bytes> <checksum> <extra>`.

Before a pair is parity-checked or scored, each arm must time exactly one positive READY/DONE
region, print all four RESULT fields, and run the configured `iters`, and both arms must report the
same RESULT bytes. A pair that fails invalidates its own row only.

The kit's runner is `core-std-bench`, the native `core/programs/core_std_bench` package, built
into the kit beside an installed `exec.hcfg` that pins both arms. The kit build
(`root//bench/perf-canary:board-core-std`) runs its `check` and refuses a kit whose arms
disagree. Checksum cases must match exactly. A case whose output bytes differ by design is
checked against an independent decoder:

- zstd and gzip output must decode with `std.zstd` or `std.flate` back to the corpus.
- JSON writer output must be value-equal under `std.json`.
- WebSocket frames must be equal byte for byte.
- Float text must round-trip through `std.float.parse64`.

The nightly perf board runs the kit's `measure`: one warmup run of each arm, then five
alternating AB/BA pairs, scoring each arm's median wall. It reports Hirsel/SOTA as `wall` and
renders the head ratios on PERF.md under "Core & Stdlib vs SOTA Baselines".

From a kit directory:

    ./core-std-bench '--hirsel-exec=exec.hcfg hirsel,sota' check .
    ./core-std-bench '--hirsel-exec=exec.hcfg hirsel,sota' measure . [--samples 5] [--warmup 1] [--json]

Both take `--only ID,ID`; an unknown id is refused. Both print every invalid row and exit 1
when any row is invalid. `measure --json` prints the board rows and each arm's median, IQR
and MAD.

### Compare two builds

`compare BASE HEAD` times the Hirsel arm of two kits in alternating pairs through
`/usr/bin/time -f %M` for peak RSS. `--counter callgrind` adds Callgrind `Ir` and
`--counter perf` adds `instructions:u` and `cycles:u`. It exits 1 when the median paired change
exceeds a budget: instructions +1.5% (`--instructions-budget-pct`), wall +100%
(`--wall-budget-pct`) and RSS +10% and 2 MiB (`--rss-budget-pct`), or when the builds did
different work. Grant it a host policy whose `time` profile runs `/usr/bin/time` with
`-f %M` and the rest of the arguments, and whose `base` and `head` labels name the kits:

    hirsel run core/programs/core_std_bench --dir WORK --grant Stdout --grant Stderr \
      --grant Tasks --grant 'Exec=POLICY time' -- compare base-kit head-kit --counter callgrind \
      --samples 3 --only utf8-validate,zstd-decode

`.github/workflows/perf-budget.yml` runs this gate on pull requests.

## Focused Zstandard comparisons

Build the release arms once. The nightly kit uses this same target.

    .buck2/bin/buck2 build --target-platforms //tools/buck2:release //bench/perf-canary:core-std-arms --show-full-output
    python3 bench/core-std/zstd_bench.py ARMS INPUT --profile package --mode warm stream --chunk 8192

The input is one nonempty uncompressed block. Supply a corpus digest with
`--sha256` and an optional original compressed frame with `--frame`.
Use the frozen Store `core/programs/store/corpus/format-25/zstd1/p-11-72.raw`
and its sibling `.zst` for a small Store control. For synthetic multi-block
inputs use 131073 bytes from the shared Zstandard conformance generator
at 0, 50, 95 and 100 percent matches, automatic literals and seed zero.
The matching digests are in the conformance corpus's `reference.json`.
Keep release and application inputs outside the checkout.

`--control std` and `--control package` fix the input digest, profile, modes
and chunk for two size controls with a pinned libzstd 1.5.7 frame:

| Control | Input | Profile | Modes | libzstd frame |
|---|---|---|---|---:|
| std | 495196-byte uncompressed release std pack (not in the checkout) | stdlib | fresh | 59257 |
| package | `core/vendor/5d/c62a4f52…` (179626 B) | package | warm, stream with 8192-byte chunks | 41246 |

Beyond the full cross-decoding above, each arm must give the same frame in
every listed mode, the peer frame must equal the pinned SHA-256, and the
native frame must be no larger than the peer. The last JSON line reports
both sizes and their difference.

| Profile | Level | Window log | Checksum |
|---|---:|---:|---|
| store | 1 | 17 | off |
| publication | 1 | 17 | on |
| instance | 1 | 19 | off |
| compiler | 3 | 21 | off |
| text | 3 | 18 | on |
| stdlib | 9 | 22 | off |
| package | 19 | 23 | off |
| host | 19 | 27 | on |

Each arm uses one thread, no dictionary, a pledged content size and the same
destination capacity. The host preset refuses inputs above 64 MiB. At larger sizes libzstd can
automatically enable long-distance matching, which the native arm lacks. `fresh` and `fresh-stream` build and
drop a context per frame. `warm` and `stream` prime and reuse it.
Streaming uses chunks of `--chunk` input bytes followed by a finish step.
The destination is pre-touched outside the gate. The timed loop folds the
length and a rotating output byte for every iteration.

By default the command checks full output bytes only. Each decoder must read
both encoders' frames and the optional original back to the exact input.
`--calibrate-ms 3000` separately exercises the native adaptive timer with
one-second batches. For paired measurements use `--samples N --iters I`
with a fixed positive I for both arms. Add `--perf perf` for gated instructions
and cycles. JSON lines retain every alternating pair, throughput, process peak
RSS, exact Hirsel/Rust time fractions and a distribution-free median interval
when at least six pairs are available. Compare the compressed sizes as well
as time. A larger frame or an interval extending above one leaves parity open.

For publication, add `--profile publication --mode warm --compare-publication`.
This retains the cross-decoder checks and requires the complete frame to
match a direct native `std.zstd.encode` at level 1. The measured pair is
then reused/direct within the Hirsel binary. Each path gets one untimed
warm-up and retains its output buffer. Only the reusable path keeps an
encoder between frames. The ordinary `fresh` mode constructs a bounded
encoder per frame and is a separate operation.

### Native latency cases

Use `core-std-bench compare BASE HEAD --only readers-equal,readers-promoted,fees-boundary,fees-mixed,prepared-routes`
with two kits that contain these cases. They have no frozen SOTA counterpart.
Default rows and budgets stay unchanged. For example, with the kit's two-byte
gate file, `./core-std-hirsel fees-mixed 65536 fill` prints the usual region and
result, plus `TAIL samples operations_per_sample p99_ns`. Nearest-rank p99
covers one whole sample. DONE includes loop bookkeeping and validation.
RESULT size counts operations and its checksum stays deterministic.

- Each of 4096 reader samples calls the selective scheduler on a complete
  4096-member ready snapshot. Equal ranks select the first hint. Promoting
  the final hint to rank zero selects it instead. Check ticket identity and
  allowance, spend one byte and restore the order outside the sample.
  This measures selection without socket discovery or reads.
- Each fee sample checks eight exact 64 × 64 products divided at full width
  against fixed quotient and remainder pairs. The inputs include fractions
  around one unit, maximum words and a range of amounts and basis points.
- Each route sample checks eight lookups against an index prepared once
  from 256 literals and two parameter routes. It includes HEAD fallback,
  precedence and misses. It excludes path decoding and handler execution.
