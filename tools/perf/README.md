# Hirsel performance mining

The performance system is a pure-Hirsel portfolio miner. Build the operator from
this checkout with the shared kit and the frozen package store.

```sh
HIRSEL=/path/to/hirsel-self-host/hirsel
WORKSPACE=/path/to/workspace
PERF_SITE=/path/to/hirsel-perf-site
INSTALL=/path/to/hirsel-perf-native
$HIRSEL lock tools/perf --offline --package-store core/vendor
$HIRSEL build tools/perf/cli --frozen --package-store core/vendor --release \
  --dir "$WORKSPACE" --dir "$PERF_SITE" \
  --dir /path/to/briefs --grant Args --grant Stdout --grant Stderr \
  --grant Clock --grant Tasks \
  --grant 'Exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make' \
  -o "$INSTALL/bin/hirsel-perf"
```

Start the miner from its installation directory with the approved policy.

```sh
POLICY='--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make'
cd "$INSTALL"
bin/hirsel-perf '--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make' mine
```

The command admits the canonical portfolio from `tools/perf/mine/portfolio.hdata`,
stages portable workloads, dispatches measurements to the unreserved boxes in
`tools/pick-box.reserved`, and writes the live report to
`/path/to/hirsel-perf-snapshots/VEINS.md`. The machine-readable report is
`/path/to/hirsel-perf-snapshots/mine/coverage.json` with schema
`hirsel.perf.coverage/1`.

Useful forms are as follows.

```sh
# inspect the dispatch without measuring
bin/hirsel-perf "$POLICY" mine --plan

# select a kit and an explicit base kit for paired measurements
bin/hirsel-perf "$POLICY" mine --kit "$KIT" --base "$BASE"

# limit a run
bin/hirsel-perf "$POLICY" mine --workloads compiler,parquet --hosts box-1

# render an existing receipt directory
bin/hirsel-perf "$POLICY" mine --render /path/to/hirsel-perf-snapshots/mine
```

`git_line_diff` is excluded from ordinary admission. Forecast-only candidates do
not count as measured coverage. `parquet_hybrid_pages` remains a page-only row
under `parquet`.
