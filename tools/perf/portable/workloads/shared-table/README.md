# Shared table

Reads and updates one live service table from one, two, four and eight cores, as a request router
does with its configuration, against Rust 1.99.0 built with `-C opt-level=3 -C target-cpu=x86-64-v3`.
The total work is the same at every width, so the rows form a strong-scaling curve.

Run `bash hirsel-perf/run --rows shared-table` in a Linux x86-64 bundle with GNU Make, Rust 1.99.0
and eight distinct physical cores within the runner’s CPU affinity.

## Work

One round serves 131,072 requests over an open-addressed table of 256 services in 512 slots. Each
request takes a share of the current table and looks up 256 services in it. One request in 1,024
(`read`) or one in 16 (`update`) then sends a load change to the table's owner, which applies it and
publishes a new copy of the 12 KiB table. A unit is one request.

Every core contends for two things, which each side builds from its own standard library:

| | Hirsel | Rust |
|---|---|---|
| Current table | `posted` register of `Shared` | `RwLock<Arc>` |
| Queue of 64 changes | `conn` | `sync_channel` |
| Request loops | `task.spawn_unit_on`, one core each | `thread::spawn` |

The owner has no CPU of its own: it shares the row's CPUs with the request loops. The clock and the
counters include starting and joining them.

## Oracle

The digest covers the endpoint found by every lookup and the final table, load by load. It does not
depend on which core served a request or in what order changes arrived. A lost, repeated or torn
change alters it. Each request also checks that the table never goes back to an older version, and
the last version must equal the number of changes. Setup compares the digests of both engines on 1,
2, 4 and 8 cores, and each measured row compares them again.
