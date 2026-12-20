# Core & stdlib vs SOTA baselines

66 cases compare Hirsel's `core`/`std` against the strongest pure-Rust or C-backed
crate already in the root `Cargo.lock`. Each case runs as a child process per arm, with the
same corpus and the same fold over the outputs:

- `hirsel/`: the Hirsel arm (`core-std-hirsel`), built by the pinned compiler
  with `hirsel build bench/core-std/hirsel --release -o KIT/core-std-hirsel`.
- The SOTA Rust arm (`core-std-sota`) is a frozen offline control at
  `1163d25ed7fd1151459fc48aa21dac0392a6eb7f` (pinned in `control.json`), built with cargo from vendored crates. CRC32C and the
  WebSocket mask are short inline Rust, as the audit specifies.
- `cases.json`: lists each case with its baseline, starting `iters`, target ratio, tradeoff tag
  and parity oracle.
- The kit carries the corpus files, which `hirsel-perf kit core-std` generates deterministically
  (`tools/perf/cli/corpora.hirsel`) beside `cases.json`, with the signature and key fixtures read
  from `fixtures/crypto.json`. The `unicode/` groups belong to a separate runner and are not
  generated.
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
into the kit beside an installed `exec.hcfg` that pins both arms. `hirsel-perf kit core-std --source CHECKOUT --out KIT` builds the Hirsel arm against the
checkout's own `core/` and writes the corpora; the SOTA arm is not built natively, so a complete
kit (both arms) runs its `check` and refuses a kit whose arms disagree. Checksum cases must match exactly. A case whose output bytes differ by design is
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
(`--wall-budget-pct`) and RSS +10% with a 256 KiB noise floor
(`--rss-budget-pct`). RSS must exceed both thresholds. The four RESULT
numbers must match within each arm and across builds, including checksum and
extra. The report includes a seeded 95% bootstrap interval for each median
paired change (1,000 draws of whole pairs, seed 42). Grant it a host policy whose `time` profile runs `/usr/bin/time` with
`-f %M` and the rest of the arguments, and whose `base` and `head` labels name the kits:

    hirsel run core/programs/core_std_bench --dir WORK --grant Stdout --grant Stderr \
      --grant Tasks --grant 'Exec=POLICY time' -- compare base-kit head-kit --counter callgrind \
      --samples 3 --only utf8-validate,zstd-decode

Use `compare --self-aa KIT --full` with the `base` label pointing at KIT to
calibrate the gate. Both arms execute the same image. The report counts
individual pairs over budget and case-level false alarms. Invalid cases
still fail the command. An unfiltered comparison runs the manifest.
`--full` requires all 66 distinct rows and rejects `--only`.

For allocation trials, link both arms against the allocation-count runtime
and `core/tools/measurement_allocation_count.c` with `-Wl,--wrap=write`.
`--allocations` requires the cumulative `BENCH_ALLOCATIONS READY` and
`BENCH_ALLOCATIONS DONE` markers on stderr. The gate checks their difference
with zero slack whenever present and rejects unstable or one-sided counts.
Keep these instrumented trials separate from ordinary timing runs.

### Native latency cases

Use `core-std-bench compare BASE HEAD --only readers-equal,readers-promoted,fees-boundary,fees-mixed,prepared-routes`
with two kits that contain these cases. They have no frozen SOTA counterpart.
With the kit's two-byte
gate file, `./core-std-hirsel fees-mixed 65536 fill` prints the usual region and
result, plus `TAIL samples operations_per_sample p99_ns`. Nearest-rank p99
covers one whole sample. After timing, each run emits `BIN ns count` for
every distinct duration. The harness checks the weights and p99 against
TAIL, merges bins across rounds and checks pooled p99 against the wall
budget. Multiple rounds require bins. DONE includes loop bookkeeping and validation.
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

### Streaming decoder cases

`decoder-checksum-{short,long,mixed}` and `decoder-stream-{short,long,mixed}` run under
`compare --only` like the latency cases and have no SOTA counterpart. The canonical workload
lives in `hirsel/stream_decoder.hirsel`: 4,000 length-prefixed events (2,820,865 bytes) from a
splitmix64 seeded 20261220, decoded by `hirsel/events.hirsel`. Chunks are 64 bytes (`short`),
64 KiB (`long`), or `1 + next() % 8191` bytes from a splitmix64 seeded 7 (`mixed`, 658 chunks).

Before READY every case decodes the clean stream and the stream with a truncated trailer in
its own chunking. It refuses to time unless the event count, checksum `172dd8c453c1654a`,
byte and event tallies, and the `TruncatedPayload(at 2820865, len 100, have 37)` prefix match
the independent oracle values. `checksum` times the length and payload folds over the spans the
decoder hashes, cut where the chunks cut them. `stream` times `events.feed` over every chunk and
`events.finish`. Both flip the last payload byte on each pass so no pass is hoisted, and both
report the stream length as RESULT size.
