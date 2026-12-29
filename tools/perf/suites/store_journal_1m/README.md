# Store journal capacity

`core/programs/store/journal_bench.hirsel` drives one Log Unit on a real directory. It sends 104-byte frames with the head's two credits, rotates at a fixed size, and runs the file operations of a Directory cut behind each rotation. It counts the Log Unit's own completions, so other traffic on the device is not in its numbers.

It measures the journal alone: no transaction, encoding or publication runs. A rate here is a ceiling for the Store, not a Store rate.

## Build

Copy `store`, `claim_rule` and `store-history` from `core/programs` into a scratch directory alongside a copy of `core/vendor` named `vendor`. Add `("journal_bench.hirsel", "journal_bench")` to the scratch Store package's `sources` and write a workspace with `members: ["claim_rule", "store", "store-history"]`. Run these commands from that directory.

```sh
hirsel lock . --offline --package-store vendor
hirsel build store --entry store@1/journal_bench/main --release --dir DIR \
  --grant Clock --grant Tasks --grant Stdout --grant Args \
  --set build.root_limit=1073741824 --frozen --package-store vendor -o journal-bench
```

Run it on ext4 with `data=ordered`. It works in a new directory under `DIR`, relative to where it starts, and removes that directory at the end.

## Modes

- `backlog WIDTH 0 SECONDS CUT_MIB PACK_MIB`: a group of WIDTH frames is always ready.
- `closed WIDTH CALLERS SECONDS CUT_MIB PACK_MIB`: each caller sends its next frame after its last is acknowledged. `closed 1 1` is the depth-1 control.
- `offered WIDTH RATE SECONDS CUT_MIB PACK_MIB`: frames arrive at RATE a second. A call's latency starts at its arrival, so a stall is charged to every call behind it.
- `steps WIDTH PACK_MIB ROUNDS`: times each file operation alone, or beside a running cut when PACK_MIB is not 0.

The Log Unit joins two queued groups of at most 256 frames together, so width 128 can write 256 frames at once.

## Output

- `gap_us`: time between two physical completions, apart for `cut` (a rotation or cut is running) and `quiet`. The rows below `cut` split it by the stage in which the gap ended.
- `slow`: samples of at least 512 us, twice the interval that 1M frames a second allows at width 256.
- `call_us`: a frame's latency.
- `turn_us`: from sending a rotation to the first acknowledgement behind it.
- `rotated_us`: from sending a rotation to its answer.
- `late`: loop passes with the segment at twice its cut size because the last cut had not finished.

The run fails if the last END is not the acknowledged end. Compare two builds in interleaved pairs on pinned cores and a quiet disk: other tenants' syncs share the device queue.
