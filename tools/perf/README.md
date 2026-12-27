# Hirsel performance mining

The performance system is a pure-Hirsel portfolio miner. Build the operator from
this checkout with the shared kit and the frozen package store.

```sh
HIRSEL=/home/sam/.cache/hirsel/self-host/hirsel
$HIRSEL lock tools/perf --offline --package-store core/vendor
$HIRSEL build tools/perf/cli --frozen --package-store core/vendor --release \
  --dir /workspace --dir "$HOME/.local/share/hirsel-perf-site" \
  --dir /workspace/code/hirsel-briefs --grant Args --grant Stdout --grant Stderr \
  --grant Clock --grant Tasks \
  --grant 'Exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make' \
  -o "$HOME/.local/share/hirsel-perf-native/bin/hirsel-perf"
```

Start the miner from its installation directory with the approved policy.

```sh
POLICY='--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make'
cd "$HOME/.local/share/hirsel-perf-native"
bin/hirsel-perf '--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make' mine
```

The command admits the canonical portfolio from `tools/perf/mine/portfolio.hdata`,
stages portable workloads, dispatches measurements to the unreserved boxes in
`tools/pick-box.reserved`, and writes the live report to
`/workspace/notes/hirsel-perf-snapshots/VEINS.md`. The machine-readable report is
`/workspace/notes/hirsel-perf-snapshots/mine/coverage.json` with schema
`hirsel.perf.coverage/1`.

Useful forms are as follows.

```sh
# inspect the dispatch without measuring
bin/hirsel-perf "$POLICY" mine --plan

# select a kit and an explicit base kit for paired measurements
bin/hirsel-perf "$POLICY" mine --kit "$KIT" --base "$BASE"

# limit a run
bin/hirsel-perf "$POLICY" mine --workloads compiler,parquet --hosts bazelbox-02

# render an existing receipt directory
bin/hirsel-perf "$POLICY" mine --render /workspace/notes/hirsel-perf-snapshots/mine
```

`git_line_diff` is excluded from ordinary admission. Forecast-only candidates do
not count as measured coverage. `parquet_hybrid_pages` remains a page-only row
under `parquet`.
