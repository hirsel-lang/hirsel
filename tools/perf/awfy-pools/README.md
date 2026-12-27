# AWFY document pools

Run the two document-lifetime cases from [Are We Fast Yet](https://github.com/smarr/are-we-fast-yet/tree/f35aed0a61171594804a44efe9d75f1f35360700) on Linux. Use the paired `pools` entries in `hirsel-public-benchmarks/bench/awfy`. Both sides build and verify one document per inner iteration, then discard its descriptor lists and one-based links. Storage reserves child slots before descending. Json keeps input spans, decoded bytes and the object hash index for that document. Original Json and Storage belong in separate experiments.

| Case | One outer iteration | Pinned input | Exact line per process |
| --- | ---: | --- | --- |
| JsonPool | 100 documents | 25,820-byte RAP document | `verified checksum=156` |
| StoragePool | 1,000 trees | depth 7 | `verified checksum=5461` |

## Prepare

Build the standalone runner from this directory. Set `AWFY` to the absolute AWFY package directory in hirsel-public-benchmarks (as of `17a04a3fae863f972c4642686cf33f980812afd4`). Set `UPSTREAM` to the upstream checkout at `f35aed0a61171594804a44efe9d75f1f35360700`, `GOOSE` to the release compiler at `d5ae5bbda990923fa4129f969c7f853c20d4d1e6`, and `RUN` to a new absolute scratch directory. The entry selection affects only the manifest in the copy.

```sh
mkdir -p "$RUN"
"$HIRSEL" test . --all --exact local/awfy_pools@1/main/only_matched_pool_pairs_contribute_per_document_counts
"$HIRSEL" build . --release --grant Exec=host -o "$RUN/awfy-pools"
cp -R "$AWFY" "$RUN/source"
sed -i 's/module: Some("harness")/module: Some("pools")/' "$RUN/source/hirsel/hirsel.hdata"
(cd "$RUN/source" && "$HIRSEL" build hirsel --release --set build.root_limit=67108864 -o "$RUN/hirsel-pools")
"$GOOSE" -O2 --standalone -o "$RUN/goose-pools.c" "$AWFY/goose/pools.goose"
clang -O2 -w -ffp-contract=off -gline-tables-only "$RUN/goose-pools.c" -o "$RUN/goose-pools" -lm -pthread -ldl
cp "$UPSTREAM/test.conf" "$UPSTREAM/rebench.conf" "$RUN/"
awk -F"'" '/RAP_BENCHMARK_MINIFIED = / {printf "%s", $2}' "$UPSTREAM/benchmarks/JavaScript/json.js" > "$RUN/rap.json"
```

## Measure

Choose one allowed physical core with an idle sibling. Record the CPU, governor, load and system pressure before and after the batch. Keep the host, affinity and release flags fixed. Use `core` for the Intel hybrid P-core PMU and `generic` for a single PMU with `instructions:u` and `cycles:u`. Linux perf must support the requested events.

```sh
cd "$RUN"
taskset -c "$CPU" setarch -R ./awfy-pools core > pools.json
```

The runner pins both configuration files and the RAP bytes by SHA-256. Before timing it checks every image at inner size one and the full measured size, then requires exit 1 and the failed checksum for an empty object or depth six. It checks every measured answer and verifies the image digests again at the end. Any mismatch, migration, missing counter or multiplexed event fails the batch. Use a fresh run directory for each batch.

Each case has eight adjacent pairs with alternating first position. In `awfy-pools/v1`, match `samples` by `answer.work` and `round` and keep `slot` for execution order. Each `process` measures one launch from perf, including setup, verification and teardown. CPU is user plus kernel time. Hardware events count user mode only. Divide process totals by `answer.work.documents` to reproduce `per_document`. The checksum identifies the answer and never serves as a timing divisor.

Keep all samples and raw `stats/CASE-ROUND-SLOT` files. Compare elapsed, CPU, instructions and cycles independently. Use user cycles over reference cycles on P-cores to check clock variation. Inspect context switches, major and minor faults and system time before attributing elapsed differences to code generation. Page faults do not count allocator calls.

## Profile a verified release

Use the [hotspots consumer](../hotspots/README.md) to rank exclusive source costs. Run after the pool checks above. In the scratch manifest set `build: Some(Build(root_limit: Some(67108864))),` alongside `program` so `prof run` builds the same executable. Set `REPO` to the Hirsel checkout and `REV` to the benchmark commit. Run with Bash from the prepared directory.

```sh
set -euo pipefail
for name in JsonPool StoragePool; do
    mkdir "$name"
    if [[ $name == JsonPool ]]; then
        args=(JsonPool 200 100 "$(<rap.json)")
    else
        args=(StoragePool 45 1000 7)
    fi
    (cd source && taskset -c "$CPU" "$HIRSEL" prof run hirsel --release \
        --pmu instructions --set host.prof.cpu_hz=199 \
        --out "$RUN/$name/profile.hprof" --json -- "${args[@]}") \
        3>"$name/guest.out" 4>"$name/guest.err" >"$name/run.json"
    (cd source && "$HIRSEL" prof costs "$RUN/$name/profile.hprof" \
        --limit 8192 --json) >"$name/remarks.json"
    ./awfy-pools --hotspot-input "$name" >"$name/consumer-input.jsons"
    (cd "$REPO" && "$HIRSEL" run tools/perf/hotspots -- "AWFY $name" \
        "$REV" "$RUN/$name/remarks.json") <"$name/consumer-input.jsons" >"$name/diagnostic-only.jsonl"
done
```

The two cases share an executable. The adapter checks the archive path, captured argument vector, pinned input digest, guest line for every outer iteration, and sampled image against `hirsel-pools`. It refuses empty, lost, throttled, truncated or unresolved samples, stale or unverified source, and truncated tables. The adapter reads the complete `prof costs` report from `remarks.json` and passes it with the receipt to `hotspots`, which checks the release identity and ranks exclusive samples.

Keep the quality warnings. A degraded capture can suggest a site to inspect but cannot establish its instruction share. Use `hirsel prof annotate "$name/profile.hprof" DEF_PATH --code --limit 8192 --json` to inspect emitted ranges. Check that the code table is complete and every function decoded fully. For exact instruction weights, independently sample the same image with a precise hardware event and map executable offsets through its ELF load segments. A sampled call site can include callee work. Test any proposed change on the original verified documents before assigning savings.
