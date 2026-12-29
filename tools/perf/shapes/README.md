# Boundary and history probes

Run from the root of a synced checkout on an available measurement host.
Set `source` to the final, durable location of this run's raw results.
The revision identifies the measured standard library in the shared kit.
Record the benchmark commit separately when collecting the files.

```bash
set -euo pipefail
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" HIRSEL_MAX_JOBS=8
export HIRSEL="$HIRSEL_CACHE_DIR/compiler-kit/hirsel"
run=$(mktemp -d "$HOME/.cache/hirsel-scratch/shapes.XXXXXXXX")
revision=$(head -1 "$HIRSEL_CACHE_DIR/compiler-kit/revision")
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
* `std.omap.snapshot-drop` measures retention and release independently.
  At 32, 33, 1024 and 1025 keys, compare packed and aged trees with
  u64 keys and values, then with Store-like 21-byte keys (19 common
  prefix bytes and a big-endian suffix) and 128-byte Arc payloads.
  These are map operations without Store I/O.

## Snapshot windows

Each arm builds eight independent trees. Version 0 is the initial
tree. Versions 1 through 40 each replace one value in the same seeded
shuffled key order, wrapping for small trees. Each version has its own
root. The tree fields describe the initial root. Count one operation
per retained or released holder across all eight histories.

| Variant | Timed work per history | Roots left live |
|---|---|---|
| `retain` | Snapshot versions 8–39 into preallocated slots | 8–40 and the 32 copies |
| `shared` | Release the original holders of 8–39 | 40 and copies of 8–39 |
| `forward` or `reverse` | Release the last holders of the indicated batch ending at 39, oldest or newest first | 40 and the indicated prefix starting at 0 |
| `final` | Release version 40 after all earlier versions are gone | None |

The batch sizes are 1 and 32. The prefix lengths are 0 and 8. Targets
are selected before timing. A release swaps an empty map into a slot
and drops the old map immediately. The timer excludes building trees,
releasing unrelated versions and checking every surviving holder
against an independently updated ordered list, including both endpoints.
The retention window measures acquiring holders. It does not estimate
resident bytes. The last root can release an entire tree, so compare
the same window across shapes.

## Screening

Each arm warms once. Nine pairs alternate AB, BA, starting with AB.
Raw nanosecond arrays share pair indices. Normalize by logical bytes
or counts of replacements or root holders before taking the paired
right/left ratio. Report
arm medians, the median ratio and each relative median absolute
deviation (MAD) in parts per million. Flag either direction when at
least eight pairs agree, the slower/faster ratio is at least 1.15,
and the excess exceeds four times the largest relative MAD. These
are screening heuristics. The probes measure neither application
frequency nor savings. Recheck leads with the named consumer before
attributing costs.
