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
| `one_giant_paragraph` | 100,000 | 1 | Line breaking and placement across the entire paragraph |

Each sample starts with a bold range. One author types near the middle while
another, still on the same initial revision, inserts text, clears part of the
bold range and formats the insertion. The local input function has no wait
effect and receives no transport capability. The local draw must finish with
one pending operation before opening the Place. Network overlap must be zero.

The incremental path uses the UI line index and change note, Fugue insert and
mark deltas, and a cache of independently wrapped rich paragraphs. It calls
`crdt.project` over each changed mark range with a limit of 16 results.
The projected scalar endpoints are absolute. An oversized result fails the
sample. These edits preserve paragraph boundaries and use fixed line spacing.
Opening the editor builds the paragraph layouts and discards the styled runs.
Before the first change to each affected paragraph in an edit batch, the
editor reconstructs its old runs from the current text and marks. A keystroke
needs just the caret paragraph. For a peer batch a map keyed by paragraph
index keeps the first snapshot across later changes to the same paragraph.
Peer deltas use the shared writer's `external_splice` and `external_marks`
operations. Projected spans reuse byte offsets at the window boundaries.
The editor passes each affected layout, its prior spans and the new runs
to [`ui_text.text.relayout_rich_text`](https://github.com/hirsel-lang/ui/tree/e03e70b906fbee9abe33e514a3bcbcb6593159c1/ui_text)
with the same font registry. The library updates both layout and spans.
The editor releases the map and updated spans before drawing. The library can
reuse matching printable ASCII glyphs for independent faces. With the vector
font used here, it writes changed glyphs into the retained buffer and skips
line breaking when the paragraph fits on one line. Contextual shaping,
hard breaks and Unicode fall back to fresh layout.

The full oracle reads the entire text and all spans, uses a separate font
registry and calls `layout_rich_text` for every paragraph after each edit.
Both use the same geometric fallback font and emit the visible glyphs into a
600 × 480 UI scene. Both reserve space for 20 lines of instances using the
first visible line's glyph count. After each edit the harness compares text, marks, byte
offsets, lines, glyphs, stops and scene words. It also checks the opposite
delivery order and a duplicate. The mixed-direction law includes Hebrew,
combining marks, emoji and a non-BMP insertion.

## Reading the results

Five interleaved samples per engine run both paths and their equality checks.
The engine selects which local and peer intervals count toward instructions
and cycles per edit. `hirsel` counts incremental work and `full_recompute` counts
reconstruction. Both report the four monotonic timings and paired speedups
(full time divided by incremental time). To reproduce the single-paragraph
case, run `bash hirsel-perf/run --rows collab-writing/one_giant_paragraph`.

The measured engine also reports these phases. The portable runner divides
their totals by two edits. The `local_` and `peer_` fields are per event.

| Metric | Interval |
|---|---|
| `prefix_read_ns` | Time inside `byte_at` building prefixes for scalar-to-byte conversions. Local typing already has its byte caret. |
| `span_materialize_ns` | Only `crdt.project` on incremental mark changes or `crdt.spans` on the full path. The local insertion has no mark change. |
| `local_prior_capture_ns`, `peer_prior_capture_ns` | Looking up affected paragraphs and saving their old runs before mutation, inside the incremental timing. Full recomputation takes no snapshots. |
| `run_construction_ns` | Converting the editor's marks and text into UI styled runs, averaged over both edits |
| `shaping_ns` | The complete reflow or fresh layout call, including line breaking, placement and allocation |
| `local_glyphs_shaped`, `peer_glyphs_shaped` | Changes in the selected font registry's shaped glyph count, excluding glyphs reused during reflow |

These intervals exclude other work such as applying CRDT operations, editing
the UI model and emitting the scene. The full path pays for a set of clock
reads per paragraph. Epoch 4 charges prior capture to each edit and avoids
retaining runs for every paragraph. Compare absolute incremental and full times across versions.
Each full draw follows its incremental counterpart, so allocation effects can
also change the full time and the resulting ratio.

Before each timed sample, GNU time records peak RSS in three separate
processes. `incremental_peak_rss_bytes` covers opening the document and
applying both edits with one live editor. `oracle_peak_rss_bytes` covers
opening and rebuilding from scratch after each edit. Both include the seed
and peer operations. `place_peak_rss_bytes` covers only the process that
loads the two serialized batches and exercises the Store and subscription.
The oracle and parity run must reproduce the exact bytes that process used.
`peak_retained_memory_bytes` remains the peak RSS of the combined parity
run. These process high-water marks include runtime overhead and cannot
be added together to infer allocator retention.

The workload and the shared-writer fixtures use the same
[Fugue kernel](https://github.com/hirsel-lang/crdt/tree/eae41e2389d35cd17afcbaafb79500e84e3a4b6f/packages/crdt).
`crdt_keystroke_ns` and `crdt_apply_ns` repeat the native
[CRDT benchmark](https://github.com/hirsel-lang/crdt/blob/3cda7842f385689b2b73e3b053b3ecc670d6ae42/bench/RESULTS.md)
operations on this row's seed (insert plus UTF-16 mapping, then remote
apply). The lock and vendored packages include the UI libraries and the
toolchain's published dependencies. The CRDT repository's `oracle/traces.txt`
pins external files by digest. Their payloads are absent, so these rows
do not download or replay the external corpus.

A disposable directory Store runs under Runner's lifecycle fixture over
loopback. Two recovered transactions append the encoded edit batches, one per
row. The subscriber must see exactly those bytes and the acknowledged Store
version. The reported lag averages the two observations within each sample.
An image already visible when its reply arrives has zero remaining lag and
increments `visible_before_ack`. Sizes are maxima over the two edits. The
operation bound is 512 bytes, the full framed request bound is 4,096 bytes
and the stored row bound is 1,024 bytes (tree key plus the staged value,
including its schema tag). TCP headers, replies, journal framing, indexes
and recovery receipts are outside `store_bytes_per_edit`. Actual synced
Store journal bytes per edit are captured separately via Store's bounded
wait trace (`store.journal.capture_wait` + `store.open_wait_trace`) and
reported as `journal_bytes_per_edit`, strictly separate from the stored
payload size (`store_bytes_per_edit`).

Each edit hits a cover without touching the membership read. The query
returns its bound grant's check time. A fresh stamp proves a real recheck
on each delta. A two-millisecond separation before submission isolates the
millisecond stamps from one another and falls outside all latency windows.
Switching from direct to team access preserves the prior visible value and
rows. The subsequent team-only revocation must reach that same subscription
and retract both rows. This proves the earlier silent read-set change and
counts one unchanged rerun. A third write must stay hidden through a later
membership update and clean subscription close. Opt-in bounded Runner dev
inspection (`HostDesk` `dev trace` / `dev views`, disabled by default and
turned off after reading) reports the real per-view `permission_recheck`,
`unchanged_reruns`, and `view_fanout` counters with zero payload or caller
secret leakage.

## Shared writer Place

Portable setup selects the shared-writer recovery law in the test executable.
This keeps the example server out of the measured executable's peak RSS.
Two clients connect to the example's own Place over loopback. One observes
the other's formatted insertion on a live query and publishes its own.
After a disk reopen, retrying the first request must return the original
revision. The reader checks both revisions, authors, proofs and edit bytes.
This check uses the example's own small seed and anonymous session. Its
snapshot writes stay outside the three timed, permission-bound edit rows.

The [UI example at 6658002](https://github.com/hirsel-lang/ui/tree/66580027ac91c65beac90cf4020b1a3c9fb46c1c/examples)
uses local packages that Hirsel cannot pack as Git dependencies.
`fixtures/shared_writer_doc/doc.hirsel` and
`fixtures/shared_writer_place/place.hirsel` are verbatim from that commit.
Their library manifests omit the standalone server and upstream test
targets and share the example's CRDT pin. The lifecycle helpers in
`hirsel/example.hirsel` follow the example's `journey.hirsel`.

## Host paint receipts

The shared writer's headless path writes a raster and the web path returns a frame.
The Linux tracer can receive Wayland presentation feedback. The example
still needs to associate that feedback with each writer event and profile.
The web host needs an actual frame presentation callback. The recurring
rows end at draw-stream production and report each missing observation.

For a separate host observation, pass the built `writing` executable the
profile, `incremental` or `full_recompute`, and a third argument containing a
JSON object of at most 1,024 bytes. Set `source` to `shared_writer`, `host` to
`native` or `web`, and `profile` to the same row ID. Supply host monotonic
nanoseconds for `local_input_ns`, `local_draw_ns`, `local_present_ns`,
`peer_edit_ns`, `peer_draw_ns` and `peer_present_ns`. Each triple must advance
strictly. Use positive increasing `local_frame` and `peer_frame` IDs.
`local_present_frame` and `peer_present_frame` must match them. Both
`local_present_clock` and `peer_present_clock` must match `clock`.

- For native Wayland set `observed_by` to `wp_presentation_feedback`,
  `clock` to `CLOCK_MONOTONIC` and both `local_hw_completion` and
  `peer_hw_completion` to true. Use the actual display time from
  `win_native.presented` converted from microseconds to nanoseconds.
  Discard zero timestamps and callback arrival times.
- For a platform callback reporting actual display, use
  `observed_by` = `platform_presented` and `clock` = `host_monotonic`.
  Frame construction, GPU submission and `requestAnimationFrame` cannot
  supply this observation.

The hook validates the supplied metadata and timestamps. The host is
responsible for their provenance. The output separates input-to-present
and edit-to-present from the two draw-to-present intervals and continues
to report the missing observation for the other host.
