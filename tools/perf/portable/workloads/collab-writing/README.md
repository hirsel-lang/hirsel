# Collaborative writing

Run `bash hirsel-perf/run --rows collab-writing` in a portable bundle on Linux
with GNU time and user-mode perf counters. Select one shape by adding its ID
after a slash. From the checkout, the package laws run with

```sh
cd tools/perf/portable/workloads/collab-writing
hirsel test hirsel --frozen --package-store vendor
```

| Row | Initial scalars | Paragraphs | What a single edit invalidates |
|---|---:|---:|---|
| `100k_chars` | 100,000 | 1,000 | One wrapped paragraph |
| `10k_short_paragraphs` | 100,000 | 10,000 | One short paragraph in a large line index |
| `one_giant_paragraph` | 100,000 | 1 | The entire paragraph |

Each sample starts with a bold range. One author types near the middle while
another, still on the same initial revision, inserts text, clears part of the
bold range and formats the insertion. The local input function has no wait
effect and receives no transport capability. The local draw must finish with
one pending operation before opening the Place. Network overlap must be zero.

The incremental path uses the UI line index and change note, Fugue insert and
mark deltas, and a cache of independently wrapped rich paragraphs. It resolves
changed style ranges against the winning spans. These edits preserve paragraph
boundaries and use fixed line spacing. The cache replaces only touched entries.
The comparison reads the complete text and spans and reconstructs every layout.
Both use the same geometric fallback font and emit the visible glyphs into a
600 × 480 UI scene. After each edit the harness compares text, marks, byte
offsets, lines, glyphs, stops and scene words. It also checks the opposite
delivery order and a duplicate. The mixed-direction law includes Hebrew,
combining marks, emoji and a non-BMP insertion.

## Reading the results

Five interleaved samples per engine run both paths and their equality checks.
The engine selects which local and peer intervals count toward instructions
and cycles per edit. `hirsel` counts incremental work and `full_recompute` counts
reconstruction. Both report the four monotonic timings and paired speedups
(full time divided by incremental time). Peak retained memory is process peak
RSS across the whole sample, including the oracle and Place. It cannot
attribute retained bytes to one layout path.

The pinned Fugue kernel matches the [shared writer](https://github.com/hirsel-lang/ui/tree/71175bf74cf1a6b41e12e917b183d901c5c0bd0c/examples/shared_writer_app).
`crdt_keystroke_ns` and `crdt_apply_ns` repeat the native
[CRDT benchmark](https://github.com/hirsel-lang/crdt/blob/3cda7842f385689b2b73e3b053b3ecc670d6ae42/bench/RESULTS.md)
operations on this row's seed (insert plus UTF-16 mapping, then remote
apply). The lock and vendored packages include the UI libraries and the
toolchain's published dependencies. No external editing corpus is downloaded.

A disposable directory Store runs under Runner's lifecycle fixture over
loopback. Two recovered transactions append the encoded edit batches, one per
row. The subscriber must see exactly those bytes and the acknowledged Store
version. The reported lag averages the two observations within each sample.
An image already visible when its reply arrives has zero remaining lag and
increments `visible_before_ack`. Sizes are maxima over the two edits. The
operation bound is 512 bytes, the full framed request bound is 4,096 bytes
and the stored row bound is 1,024 bytes (tree key plus the staged value,
including its schema tag). TCP headers, replies, journal framing, indexes
and recovery receipts are outside those byte counts.

Each edit hits a cover without touching the membership read. The query
returns its bound grant's check time. A fresh stamp proves a real recheck
on each delta. A two-millisecond separation before submission isolates the
millisecond stamps from one another and falls outside all latency windows.
Switching from direct to team access preserves the prior visible value and
rows. The subsequent team-only revocation must reach that same subscription
and retract both rows. This proves the earlier silent read-set change and
counts one unchanged rerun. A third write must stay hidden through a later
membership update and clean subscription close. These counts describe the
controlled events in the workload. Runner exposes no general per-view
invalidation or fanout counters here.

## Host paint receipts

The shared writer is a local example. Its headless path writes a raster and
the web path returns a frame. Neither supplies a presentation timestamp.
The recurring rows end at draw-stream production and explicitly report
missing native and web presentation coverage.

For a separate host observation, pass the built `writing` executable the
profile, `incremental` or `full_recompute`, and a third argument containing a
JSON object of at most 1,024 bytes. Set `source` to `shared_writer`, `host` to
`native` or `web`, and `profile` to the same row ID. Supply host monotonic
nanoseconds for `local_input_ns`, `local_draw_ns`, `local_present_ns`,
`peer_edit_ns`, `peer_draw_ns` and `peer_present_ns`. Each triple must advance
strictly. The output separates input-to-present and edit-to-present from
the two draw-to-present intervals. These externally supplied observations
stay separate from the recurring kernel measurements.
