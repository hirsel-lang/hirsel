# Seed campaigns

A campaign runs the repository's seeded laws on fresh seeds with `hirsel test --sim`. The nightly
workflow `vopr.yml` runs one every day.

| Tool | Does |
|---|---|
| [`core/tools/sim_campaign.py`](../core/tools/sim_campaign.py) | runs each law at seed 0 and writes `manifest.json`, with the laws in groups that one command can run |
| [`tools/sim-campaign`](sim-campaign) | runs the groups in a manifest: `batch` for one range of seeds, `sweep` until a time limit, `reds-first` for the failing seeds of earlier nights |
| [`tools/nightly-vopr.sh`](nightly-vopr.sh) | builds the kit, runs each shard and joins the results of a night |

From the repository root, with `HIRSEL_BIN` set to a native `hirsel`, run one law on fresh seeds:

```sh
python3 core/tools/sim_campaign.py --compiler "$HIRSEL_BIN" --work /tmp/campaign --law DEFINITION
python3 tools/sim-campaign batch /tmp/campaign/manifest.json --first-seed 1 --results /tmp/campaign/results.jsonl
```

The first command creates the `--work` directory, which must not exist. `--list` prints the laws
instead. To run a failing seed again, use `--law DEFINITION --seed S` without `--work`.

The results file has one row for each law and seed. `batch` exits 0 when every law passed, 1 when
a law failed or a seed gave no verdict, and 2 when no seed ran.

## Coverage

`batch` and `sweep` save one [coverage profile](../docs/coverage.md) for each group, in a directory
beside the results file: `results.coverage/GROUP.json`. The nightly merges the profiles of each
shard into its `coverage` directory.

- Laws with different launch settings are in different groups, because coverage takes one setting
  for each package.
- Laws that declare probes, and Runner laws adapted to the simulated network, run without coverage.
- A law that loses its verdict to coverage, or passes its output limit with it, runs again without.
- Coverage never changes the exit status.
