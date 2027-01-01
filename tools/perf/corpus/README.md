# Matched kernel timings

On Linux x86-64-v3 with taskset and GNU binutils, build the runner and pass the two compiler executables, one core, an output directory and one or more shard directories. Use absolute paths and distinct shard basenames.

```sh
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
h="$HIRSEL_CACHE_DIR/live/hirsel"
"$h" build tools/perf/corpus/run --release -o /tmp/corpus-run
/tmp/corpus-run "$h" "$(command -v rustc)" 8 "$PWD/results" "$PWD/tools/perf/corpus/tsvc"
```

Each shard has a Hirsel package, peer.rs and ledger.tsv. Both programs print tab-separated kernel and rounds for `list`, and kernel, positive integer ps/element and digest for `ROUNDS KERNEL`. The lists must agree. Each ledger row has eight tab-separated fields in order — source, revision, path, item, outcome, kernel, shape, note. The first four identify an item. Use ported or same with a listed kernel, or blocked or inapplicable with a reason and a dash for an absent kernel.

The runner writes raw.tsv and ranked.tsv under each results/SHARD. It takes each side's minimum of three alternating pairs. Any digest disagreement leaves the ratio blank (a dash) and fails the run after writing the tables. Name the Hirsel function after the kernel so the runner can associate direct_vectorize decisions by source location even after inlining. When no vectorizer decision exists the runner uses a matching check remark, or a dash if neither exists. Use remarks.json and the binaries to investigate and fill in the cause column.

Start the note with held-out to exclude a kernel from mining. Both reason and cause then read held-out. The runner prints separate geometric means for held-out and mined kernels across the supplied shards, excluding digest failures.

For a generic loop shared by two precisions, use the same suffix (_f32 or _f64) on the dispatch function and the listed kernel. The source name and enclosing symbol then identify the inlined loop.
