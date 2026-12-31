# Edit to running result

Measure a release build and the resulting program through exit on Linux. Each command must exit successfully and produce its exact expected stdout, including newlines. The [cases](targets.hirsel) exercise hjq rounding, Codebase history formatting against a local empty project, and the headless Ramshoot simulation with 254 bots. The simulation checks the full state, packet and combined digests along with the edited statistics.

## Run

Stage uncompressed Git archives for the requested repositories in a scratch directory on the benchmark host. Set `CHECKOUTS` to the local directory containing the repositories, `BOX` to the selected host and `RUN` to an existing absolute scratch directory there. The default all-target run includes the three repositories. An explicit `hjq hirsel-codebase` run stages only those two repositories and never wakes Ramshoot. Run the following in Bash.

```bash
set -eo pipefail
for repo in hirsel-hjq hirsel-codebase; do
    src="${CHECKOUTS:?}/$repo"
    sha=$(git -C "$src" rev-parse HEAD)
    printf '%s %s\n' "$repo" "$sha"
    git -C "$src" archive --format=tar "$sha" | ssh "$BOX" "tee '$RUN/$repo.tar' >/dev/null"
done
```

On that Linux host, start at the Hirsel repository root with the same `RUN` and an allowed CPU list in `CPUS`. The shared kit needs its sibling `revision` file. Use the existing package store and shared cache. The runner uses Git, GNU tar, grep and coreutils under `/usr/bin`.

```bash
export HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" HIRSEL_MAX_JOBS=8
"$HIRSEL" build tools/perf/edit-loop --release --locked --grant Exec=host -o "$RUN/edit-loop"
cd "$RUN"
taskset -c "$CPUS" ./edit-loop --json "$HIRSEL" hjq hirsel-codebase > edit-loop.json
```

With the staged archives in `RUN`, invoke `./edit-loop --json "$HIRSEL" hjq hirsel-codebase` to select multiple targets. A single target remains supported, and omitting targets preserves the historical all-target behavior. The runner reads each commit with `git get-tar-commit-id`, extracts each archive under a fresh directory, builds with `--locked`, and removes that directory on return. Keep the receipt and discard the staged files after measurement.

## Read the receipt

Before the warm build, the runner appends a fixed-width comment derived from the fresh scratch directory name to the measured file. This gives each run distinct source bytes while keeping the shared cache enabled. The comment stays unchanged for the warm build and all five pairs. To reproduce a sample's file digest, append the row's exact `source_suffix` to the archived file, then apply the replacements through that sample in order.

Codebase initializes its data directory once, outside measurement. Each pair starts by rebuilding and executing the current source unchanged. The first control checks the original answer. Subsequent controls check the preceding edit. Each edit changes just the selected expression at the same site. The runner reverses the last replacement, removes the exact comment and checks the archived source and lock bytes before returning.

The `hirsel-perf-live/v1` rows compare the median edited wall time in ms with the median no-op wall time. Each row carries the commit and lock digest, the exact source fragments and oracles in execution order, the warm sample, and separate `noop` and `edit` distributions and samples. File and stdout digests are SHA-256. A changed kit, failed command or wrong answer aborts the batch.

- One `hirsel build --release --locked --json --report-phases` per turn supplies both the executable and the instrumentation. These diagnostic wall times include reporting overhead. No separate check, link, daemon or second diagnostic build runs.
- Monotonic `total_ns` adds build and start through stdout drain and process exit. Patch writes, JSON decoding and verification are outside timing. The median and nearest-rank p95 use paired totals. With five samples the p95 is the largest observation.
- `check_ns`, `lower_ns`, `emit_ns` and `link_ns` use the reported phases, with `codegen` mapped to emit. `unattributed_ns` is computed for every sample as `build_ns - sum(ns for every phase reported by the compiler)`. It therefore includes report overhead and any phase the JSON did not name, while `total_ns = build_ns + start_ns` still reconciles exactly. The per-sample value is computed before either median or p95 is taken. An absent named phase stays absent and is never fabricated as zero. Never derive unattributed time by subtracting independent phase medians.
- Body checks use `result.reused` and `rechecked`. Native units use `native.reused` and `compiled`. `lowering_hits` counts reused lowerings and `counters.relinked` counts rewritten link members. The CLI reports a whole executable hit separately and supplies no count of retained link members. A cached executable can skip all four phases.
- The `edit-loop/v2` workload requires each edit to recheck a changed body. See `report.invalidation.reasons.body_changed`. A complete executable hit, missing saved revision, signature change or instance change aborts the pair and the run. Reuse of native units remains valid, including when all units are reused. Unchanged controls can still hit complete images. The receipt is diagnostic and leaves `qualified` false.
