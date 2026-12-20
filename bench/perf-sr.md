# Store and Runner performance rows

`tools/perf/suites/sr.hirsel` declares the Store (`store/`), Checkbox (`checkbox/`) and Metal
(`metal/`) rows; `hirsel-perf run store` (or `checkbox`, `metal`) measures a selection on the
booked host, and the nightly flight records each row in the native ledger as soon as its
oracle completes. A row's measurement names the prepared `commit`, the immutable `pins` and
the suite inputs below, and records its target digests alongside the evidence.

## Prepared inputs

- **Store.** Build the binaries with the `core/tools/store_bench` program
  (`memory` or `disk` arm; its README gives the Exec policy) under the release compiler
  and shipping runtime from `core/tools/measurement_artifacts.py`. Each
  arm supplies its `image`, baked `grant` directory, `profile`, `backend`
  and `runtime_archive_profile`. Include the binary digest under
  `pins.image`, along with toolchain and runtime provenance. Book the
  host class with the suffix `-memory`, `-tmpfs` or `-disk` and pass the
  corresponding `storage` under `store_storage`, along with `filesystem`
  and `sync` for journal and disk runs. Memory rows use `store/r1/dev`
  and `store/r1/release` (and R2/R3 where booked). Journal rows use
  `store/<phase>/<profile>/i<index>`. The real-disk row is
  `store/r4/release/fsync`. Mount the same grant on the target. Book an
  i9-13900 P-core for R1 and an admitted Boat disk for fsync.
- **Checkbox.** Prepare the Hirsel server and protocol wants from the
  same pinned wire build as the paired
  `wire-reference` and `wire-load` binaries.
  Each arm names its `image`, shared `loader` and shared `wants`, whose
  digests are `pins.image`, `pins.client` and `pins.sdk`. The request's
  `checkbox_protocol` records the common `client` and `sdk` digests.
  Assign one CPU each to the host's `server` and `client` roles. Use
  `checkbox/converge/c64`, `checkbox/memory-subscribed/c64` and
  `checkbox/memory-unsubscribed/c64`. Order arms by window and alternate
  which engine goes first. RSS uses the seeded-idle and held-session
  snapshots of the same server process.
- **Metal.** Supply the short transfer runner's `result` JSON and
  `reopen` verification log. A `place-cpu` row also reads the `cpu_window`
  cgroup sidecar. The runner records a `window` object with its unique
  `acquisition_id`, actual `host`, `cell`, `window` kind, `warmup`,
  `seconds`, `started_at`, `measured_at`, `interference` verdict and
  `durability` mode. Use `durable-before-client-ack` for the qualified
  mode. Row IDs are `metal/<cell>/place-cpu` or `metal/<cell>/tps`.
  Use independent, non-overlapping acquisitions for the two metrics.
