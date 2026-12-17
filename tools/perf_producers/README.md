# Installed Hirsel performance flows

Run with Python 3.12+ from the repository root. The Wasm flow also uses Node.js.

```sh
python3 tools/perf_producers/run_flows.py --kit /path/to/kit --flows all --runs 3 --out flows.json
python3 -m unittest discover -s tools/perf_producers -p 'test_*.py'
```

Use `--hirsel /path/to/kit/hirsel` to select the binary directly. Omit
`--out` for stdout. `--out` writes a sibling temporary file, syncs it and
renames it over the target, so an interrupted run leaves the previous file or
none. Select one flow or a comma-separated subset to run
families independently. Allow temporary space for a full kit copy and several
minutes for the first local Place build. All Hirsel subprocesses use a private
home, runtime directory and cache, one compiler job and no resident compiler.
The runner never builds a toolchain.

## Reading a report

[flows.schema.json](flows.schema.json) describes `hirsel-perf-flows/1`.
Read only `status == "measured"` rows and check each sample array has
`runs` values. A failed command, receipt mismatch or incomplete iteration
blocks the whole flow with zero runs, empty arrays and null statistics.
A blocked flow exits 3 after writing the report and naming each cause on stderr.
Use `--kit /path/to/kit --check-wasm` to verify both scalar calls without timing.
Use the failure reason for diagnosis. A local prerequisite failure does
not imply a missing compiler or runtime interface.

Each metric holds paired samples in iteration order, the median and the
nearest-rank p95. Compare like environments, harnesses and input digests.
The kit identifier covers the binary and the adjacent hirsel-build.json
when present. The input digest covers the fixture, workload selection and run
count, plus archive content or Node version where relevant. It excludes
temporary paths and per-launch Place key material.

* `cold_install_first_runnable` copies the staged kit to a fresh prefix or
  extracts a matching, trusted `--archive kit.tar.gz` with hirsel at the root.
  It times the first `hirsel run --frozen` there and checks the greeting.
  Fixture generation, archive identity verification and cleanup are outside
  the two timing intervals. Cold means a fresh installation and user cache.
  The OS page cache is left alone.
* `edit_diagnostic_live_reply` starts the local Place once. Each save introduces
  a name error and waits for a compiler diagnostic. The next save repairs the
  program and changes which note ID the handler accepts. The second interval
  includes activation and a verified public write to that generation.
* `compile_test_cache_hits` pairs build plus test on a fresh cache, after a
  byte-identical save, and after changing application and test behavior.
  The middle pair must compile zero objects, skip linking and reuse a passing
  test. The others must compile, link and execute the test. The dimensionless
  `cache_speedup_ratio` holds per-run cold / warm-after-noop ratios and their
  median separately from millisecond metrics.
* `wasm_fresh_vs_reused` builds the scalar compute fixture with the installed
  compiler. In V8, each pair times instantiation plus a checked first call,
  then a checked second call with a different value on that instance. Module
  compilation and Node startup are outside the measured intervals.
