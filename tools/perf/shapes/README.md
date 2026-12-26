# Boundary and history probes

Run from the root of a synced checkout on an available measurement host.
Set `source` to the final, durable location of this run's raw results.
The revision identifies the measured standard library in the shared kit.
Record the benchmark commit separately when collecting the files.

```bash
set -euo pipefail
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" HIRSEL_MAX_JOBS=8
export HIRSEL="$HIRSEL_CACHE_DIR/self-host/hirsel"
run=$(mktemp -d "$HOME/.cache/hirsel-scratch/shapes.XXXXXXXX")
revision=$(head -1 "$HIRSEL_CACHE_DIR/self-host/revision")
"$HIRSEL" build tools/perf/shapes --release --locked -o "$run/shapes"
(cd "$run" && ./shapes "$revision" "${source:?set the final raw.jsonl path}")
```

Collect `$run/raw.jsonl` and `$run/shapes.jsonl`. Publish the latter by
renaming a temporary file in the discovery input directory, even when
empty. Match leads to raw rows by ID. An ID describes a pair of shapes
and stays the same across hosts, dates and changes of direction.

## What one pair measures

* `core/std/list.hirsel` dispatches `find_byte2` at 16 and 32 bytes.
  Check both neighbors there, at 128 and at 160, where the 32-byte
  head leaves the first 128-byte group. A batch searches 131,072 spans
  in a shuffled 128-row corpus. Half miss and half end in CR or LF.
  Every search covers the full logical width. The scalar oracle checks
  each absolute index before timing and the batch sum afterwards.
* `core/std/omap.hirsel` keeps 16–32 rows per non-root leaf. Compare
  adjacent sizes around 16, 32 and 1024 (32 × 32). Compare packed
  `from_sorted` trees against trees aged by deleting even keys and
  reinserting them in shuffled order, and against incremental sorted
  and shuffled builds. Sizes 528 and 529 straddle a root split for
  ascending insertion. Each arm starts from a snapshot. Replay the
  same shuffled permutation for enough whole passes to replace at
  least 2,048 values. Time persistent `insert` and recording the old
  values. Check every old value, the ordered result and the retained
  snapshot outside the window. Keys and values are u64 proxies.

Each arm warms once. Nine pairs alternate AB, BA, starting with AB.
Raw nanosecond arrays share pair indices. Normalize by logical bytes
or replacements before taking the paired right/left ratio. Report
arm medians, the median ratio and each relative median absolute
deviation (MAD) in parts per million. Flag either direction when at
least eight pairs agree, the slower/faster ratio is at least 1.15,
and the excess exceeds four times the largest relative MAD. These
are screening heuristics. The probes measure neither application
frequency nor savings. Recheck leads with the named consumer before
attributing costs.
