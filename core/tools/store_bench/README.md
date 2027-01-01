# core/tools/store_bench

Prepares the Store and std.omap bench binaries that `hirsel-perf` samples for the
`store/` rows (`bench/perf-sr.md` in the hirsel-benchmarks repository):

```text
store_bench memory --host DIR [--profile dev|release]... [--store-source FILE]
store_bench disk   --host DIR [--profile dev|release]... [--runtime ARCHIVE]
store_bench read   --host DIR [--profile dev|release]... [--runtime ARCHIVE]
store_bench omap   --host DIR [--profile dev|release]... [--runtime ARCHIVE] [--benchmarks DIR]
store_bench head-turn --host DIR --kit HIRSEL --source-rev REV
```

- `memory` builds R1-R3 from `core/programs/store` plus `bench.hirsel` (entry
  `store@1/bench/main`). `--store-source` freezes another `store.hirsel` in its place.
- `disk` builds R4-R8, RB and BL15 with `disk_bench.hirsel` appended to the store module and the
  store's test sources as ordinary sources (entry `store@1/store/disk_bench_main`).
  `store/r5/release` uses workload `r5/v2`. Earlier R5 samples are invalid. Create
  `r5.ctl` and `r5.ack` with `mkfifo` beside the two-byte `gate` and run the disk image
  with `R5` under `perf stat -D -1 --control=fifo:r5.ctl,r5.ack`. The image waits for
  both acknowledgements and reports the checked version and balances after reopen.
  Divide gated user instructions by `DONE`. `COMMITS` includes 64 additional commits.
  `store/bl15r-sweep/v1/release` runs `BL15R-SWEEP cross 4 disjoint 16 64 64 -`.
  It reports clean and crash reopen and verification times from one run. The two
  scans must match the harness's schedule-dependent digests over all 4,096 rows,
  at heads 129 and 145 respectively. The crash phase adds 16 durable commits.
  `--runtime` builds the allocation-counting `hirsel-<profile>-allocations`.
- `read` builds the `store/read/` rows with `read_bench.hirsel` appended to the store module
  and no test sources (entry `store@1/store/read_bench_main`). Its first argument names a
  versioned workload (`fetch-many/v1`, `membership/v1`, `long-key/v1`, `index-last/v1`,
  `checkpoint-cache/v1`, `tier/v1`, `loaded-latency/v1`, `reopen/v1`); the rest are that workload's cell, as
  `suites.sr.read_argv` spells it. It keeps the default worker count, where `disk` pins one, so
  the separate-unit rows and the Log Unit get their own threads. Every fixture is seeded, and every timed pass checks its
  digest, read order and work counts against an oracle computed before `READY`. Tiered pager
  rows emit confirmed `PAGER` counters, lazy-checkpoint rows emit `CACHE` counters, and
  loaded-latency rows emit `WAIT` (queue vs service), `ATTRIB` (send, post-send queue, and
  reply tails across local vs separate-unit and real Store vs constant-time responder arms),
  and `TRAFFIC` counters. A `disjoint-write` writer waits for each commit before it sends the
  next, so a Store that starves it also gives the probe less competing work: read its tail beside
  `TRAFFIC ops`. `paced-write-<US>`, with the same `control-` and `unit-` prefixes, offers one
  commit every US microseconds on a fixed timeline and catches up when it falls behind. It adds
  `READS <n>` and `PACE us <US> offered <n> done <n> missed <n> overrun_max_ns <ns>`. A commit
  misses its deadline when it is not done before the next one is offered. Compare two builds
  only when `done` keeps up with `offered` in both. The batch-one local Store cells
  `alone`, `disjoint-write` and `paced-write-1000` report the latency pass's read log count
  and `MARKERS` totals at submit, dequeue, completion and reply. Each must account for all
  8,192 requests. A separate diagnostic capture checks profiler event loss and intervals.
- `omap` builds `bench/programs/omap` (entry `local/omap_bench@1/main/main`) after checking
  that `resource_refused.hirsel` is refused under LANG-12. The checkout comes from
  `--benchmarks DIR`, then `../hirsel-benchmarks`. Relative paths start at the repository root. The read-only filesystem grant supplies both files.
- `head-turn` builds the two release images that `tools/perf/head-turn` measures:
  `head-turn/runner` (entry `runner@1/runner/ordered_turn_main`, the `send-once` and `recovered`
  modes) and `head-turn/store` (entry `store@1/store/turn_transfer_main`, the `transfer` and
  `transfer-journal` modes). Each package's test sources become ordinary sources of a copy, and
  each image keeps its detached DWARF below `.build-id`. The arm checks the executable against
  its build receipt, then prints `kit_sha256`, `kit_rev`, `source_rev`, `image_sha256` and
  `debug_sha256` and writes them to `image.json`. `build.json` is the receipt that
  `tools/perf/hotspots` reads. `--kit` names the hirsel image of the Exec policy, and
  `--source-rev` the full commit of the checkout, which the arm cannot see in an exported tree.

`DIR` is the absolute directory grant the binaries are built with; mount the same directory on
the target. Each arm works in `target/store-bench/ARM`, a locked workspace (the Store arms use a
copy of `core/vendor` as the package store), and leaves `hirsel-dev` and `hirsel-release` there.
It prints each binary's sha256 for the row's `pins.image`.

A `read` binary prints `READY`, then blocks on one byte from the FIFO `DIR/gate` before each
timed pass. It then prints `DONE <digest> <ns>`, `WORK ...` and, after a latency pass,
`READS <n>` and `LAT <p50> <p95> <p99>` (nanoseconds per batch). `reopen/v1 open` prints
`WORK rows <n> open_ns <ns> version <v>` instead. `reopen/v1 load` prints `DURABLE <n>` and
waits for the driver to kill it, so `open` then reopens a store that crashed for real. The
driver saves stdout as the row's `report` next to `workload`, `response.json` and `counts`, plus
`PEAK_KB <kb>` from `/usr/bin/time -f 'PEAK_KB %M'`.
`hirsel-perf run store --evidence DIR` checks the report and adds wall time, keys per second,
p50/p95/p99 and peak RSS to the row's counters.

Run it from the repository root. It launches only `hirsel`, under an Exec policy that names the
compiler image and one directory per arm:

```bash
store_bench() {
    local i
    i=$HOME/.cache/hirsel/self-host/hirsel
    mkdir -p target/store-bench/memory target/store-bench/disk target/store-bench/read target/store-bench/omap \
        target/store-bench/head-turn/runner target/store-bench/head-turn/store
    printf 'exec_v1.Policy(profiles: [("hirsel", Profile(image: "%s", argv0: "hirsel", args: [[Rest]], env: [("PATH", Fixed("/usr/bin:/bin")), ("HOME", Fixed("%s")), ("HIRSEL_MEMORY_LIMIT", Fixed("8G"))], dirs: [("memory", "%s/target/store-bench/memory"), ("disk", "%s/target/store-bench/disk"), ("read", "%s/target/store-bench/read"), ("omap", "%s/target/store-bench/omap"), ("head-turn-runner", "%s/target/store-bench/head-turn/runner"), ("head-turn-store", "%s/target/store-bench/head-turn/store")]))])\n' \
        "$i" "$HOME" "$PWD" "$PWD" "$PWD" "$PWD" "$PWD" "$PWD" > target/store-bench.exec.hdata
    "$i" build core/tools/store_bench --grant Stdin --grant Stdout --grant Stderr \
        --grant Env=PWD --grant ReadOnlyDir=/ \
        --grant "Exec=target/store-bench.exec.hdata hirsel" --dir . -o target/store-bench/prepare
    target/store-bench/prepare "--hirsel-exec=target/store-bench.exec.hdata hirsel" "$@"
}

store_bench memory --profile release --host "$PWD/target/store-bench/host"
store_bench read --profile release --host /tmp/store-bench-host
store_bench omap --profile dev --host "$PWD/target/store-bench/host" --benchmarks ../hirsel-benchmarks
store_bench head-turn --host /tmp --kit "$HOME/.cache/hirsel/self-host/hirsel" \
    --source-rev "$(git rev-parse HEAD)"
```

Run `hirsel test core/tools/store_bench --all --grant Fs` from the repository root so the fixture grant
resolves.
