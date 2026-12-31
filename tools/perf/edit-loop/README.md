# Edit to running result

Measure a release build and the resulting program through exit on Linux. Each command must exit successfully and produce its exact expected stdout, including newlines. The [cases](targets.hirsel) exercise hjq rounding, Codebase history formatting against a local empty project, and the headless Ramshoot simulation with 254 bots. The simulation checks the full state, packet and combined digests along with the edited statistics.

## Run

The following archives work together on Linux with shared kit `91d7929c4e9e58a0734936294d3ee3c21c240b7d`. Set `CHECKOUTS` to the directory containing the repositories, `BOX` to the selected host and `RUN` to an existing absolute scratch directory there. Stage these exact commits as uncompressed Git archives from Bash.

```bash
set -euo pipefail
stage_edit_archive() {
    local repo=$1 sha=$2
    git -C "${CHECKOUTS:?}/$repo" archive --format=tar "$sha" |
        ssh "${BOX:?}" "tee '${RUN:?}/$repo.tar' >/dev/null"
}
stage_edit_archive hirsel-hjq 4721934e5330c7930c1312a96c1076d43b8534d1
stage_edit_archive ramshoot 8cee99c351552339f559a0d692965769c6cf61b6
```

On that Linux host, start at the Hirsel repository root with the same `RUN` and an allowed CPU list in `CPUS`. The shared kit needs its sibling `revision` file. Use the existing package store and shared cache. The runner uses Git, GNU tar, grep and coreutils under `/usr/bin`.

```bash
export HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" HIRSEL_MAX_JOBS=8
"$HIRSEL" build tools/perf/edit-loop --release --locked --grant Exec=host -o "$RUN/edit-loop"
cd "$RUN"
taskset -c "$CPUS" ./edit-loop --json "$HIRSEL" hjq ramshoot > edit-loop.json
```

For hjq alone, stage just its archive and pass only `hjq`. Omitting targets requests all three, including `hirsel-codebase`. The runner reads each commit with `git get-tar-commit-id`, extracts each archive under a fresh directory, builds with `--locked`, and removes that directory on return. Keep the receipt and discard the staged files after measurement.

The Ramshoot archive pins all three digests in `determinism/determinism_laws.hirsel`. Its `determinism/README.md` traces the changes in packet framing and crate contacts and records the totals for all 120 ticks. The earlier scenario at `0ff216f19db4a19a887e34c2322737b662481799` has a stale lock on this kit.

Codebase is blocked on this kit. Its archive at `d71f59af76cf9b3dd43517fcc2ab8295853aa902` fails `--locked` before measurement. Commit `50120f9d58ef9fcc74baa97a0a8eda22ad7aba60` has the same lock. Both pin `hirsel.ai/s3@2` at 2.0.7, while the kit's Store requires 2.1.1 and `hirsel.ai/xml@2`. Keep the archived locks intact and select the supported targets explicitly.

## Read the receipt

Before the warm build, the runner appends a fixed-width comment derived from the fresh scratch directory name to the measured file. This gives each run distinct source bytes while keeping the shared cache enabled. The comment stays unchanged for the warm build and all five pairs. To reproduce a sample's file digest, append the row's exact `source_suffix` to the archived file, then apply the replacements through that sample in order.

Codebase initializes its data directory once, outside measurement. Each pair starts by rebuilding and executing the current source unchanged. The first control checks the original answer. Subsequent controls check the preceding edit. Each edit changes just the selected expression at the same site. The runner reverses the last replacement, removes the exact comment and checks the archived source and lock bytes before returning.

The `hirsel-perf-live/v1` rows compare the median edited wall time in ms with the median no-op wall time. Each row carries the commit and lock digest, the exact source fragments and oracles in execution order, the warm sample, and separate `noop` and `edit` distributions and samples. File and stdout digests are SHA-256. A changed kit, failed command or wrong answer aborts the batch.

- One `hirsel build --release --locked --json --report-phases` per turn supplies both the executable and the instrumentation. These diagnostic wall times include reporting overhead. No separate check, link, daemon or second diagnostic build runs.
- Monotonic `total_ns` adds build and start through stdout drain and process exit. Patch writes, JSON decoding and verification are outside timing. The median and nearest-rank p95 use paired totals. With five samples the p95 is the largest observation.
- `check_ns`, `lower_ns`, `emit_ns` and `link_ns` use the reported phases, with `codegen` mapped to emit. `unattributed_ns` is computed for every sample as `build_ns - sum(ns for every phase reported by the compiler)`. It therefore includes report overhead and any phase the JSON did not name, while `total_ns = build_ns + start_ns` still reconciles exactly. The per-sample value is computed before either median or p95 is taken. An absent named phase stays absent and is never fabricated as zero. Never derive unattributed time by subtracting independent phase medians.
- Body checks use `result.reused` and `rechecked`. Native units use `native.reused` and `compiled`. `lowering_hits` counts reused lowerings and `counters.relinked` counts rewritten link members. The CLI reports a whole executable hit separately and supplies no count of retained link members. A cached executable can skip all four phases.
- The `edit-loop/v2` workload requires each edit to recheck a changed body. See `report.invalidation.reasons.body_changed`. A complete executable hit, missing saved revision, signature change or instance change aborts the pair and the run. Reuse of native units remains valid, including when all units are reused. Unchanged controls can still hit complete images. The receipt is diagnostic and leaves `qualified` false.
