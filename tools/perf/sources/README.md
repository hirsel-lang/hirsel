# Benchmark omissions and upstream changes

`sources` writes unmeasured experiments to `discovery-inputs/sources.jsonl`.
Run it alongside the coarse collectors. Rendering needs neither this command
nor a network connection.

Build from the Hirsel checkout with the shared kit. Set `BENCH` to the
absolute path of the `bench` directory in the hirsel-public-benchmarks checkout
and `SNAPSHOTS` to the snapshots directory. The build binds the read-only
`tree` and `bench` inputs so they stay fixed when you change directories.
If the CLI asks for approval, review the printed paths and GitHub grants
and use its exact build command. Run the executable in the snapshots directory.

```bash
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
bin="$HOME/.cache/hirsel-scratch/perf-sources"
"$HIRSEL_CACHE_DIR/compiler-kit/hirsel" build tools/perf/sources --release --locked -o "$bin" \
    --rebind-dir tree="$PWD" --rebind-dir bench="${BENCH:?}"
cd "${SNAPSHOTS:?}" || exit 1
cache=source-evidence
mkdir -p "$cache"
"$bin" "$cache" --update
```

Only `--update` contacts GitHub. It requests one page of up to 40 public
commits per watched path with a shared 20-second deadline. It uses no
credentials, follows no redirects and executes no downloaded code. A failed
fetch or invalid page leaves the previous snapshot and leads in place.
Keep a dated copy of the cache and output to preserve a particular run.

For a routine offline refresh, reuse the directory and omit the flag.

```bash
"$bin" "$cache"
```

* `upstream.json` holds the fetch time in Unix milliseconds, request URLs
  and raw response bodies. A replay checks every repository, full commit
  link and query. Updating the watch list requires a new fetch. An offline
  run can only see upstream changes through the cached page.
* `bench.json` captures the current one-level set of benchmark READMEs.
  Coverage rows cite the matching line and SHA-256 of the entire file.
  A scoped workload and a specific exclusion must match. Setup outside a
  timer, examples, general discussion and unsupported targets are insufficient.
* Each watch in [upstream.hirsel](upstream.hirsel) associates an operation
  and optimization signal in a commit subject with a local source fragment
  and an experiment. The first matching commit in API order supplies the
  pin. Explicit reverts in the page can cancel an older match. The local
  fragment must still be present. Its line number is resolved again on
  every run. Compare matched workloads before drawing a speed conclusion.
* The command rebuilds its own output on every run, including an empty
  result. Put decisions in `lateral.jsonl` or another sibling input, never
  in generated `sources.jsonl`. IDs name experiments across revisions.
  A matching ID, family and consumer pair, or pinned link in any other
  discovery input suppresses a candidate at every status, including
  `landed` and `dropped`. Missing `lateral.jsonl`, malformed required fields
  or unreadable inputs abort before the atomic output replacement.
