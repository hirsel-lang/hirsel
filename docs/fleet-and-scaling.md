# Fleet and scaling

A single Place is strictly serializable: one fenced writer processes commits in a single total order over its own embedded Store. That design removes distributed locks and cross-host coordination from the hot path, and it also sets a clear boundary. This guide explains where a single Place stops, how to partition across many Places with Place Classes and `hirsel.ai/tenants@1`, how cross-Place coordination replaces 2PC, and how Fleet moves Places across hosts without clock leases.

## Where one Place's ceiling sits

Every Place owns one Store writer, one commit history, and explicit resource bounds documented in [Place Store](/docs/place-store/#hard-limits-and-thresholds):

| Boundary | Default or hard ceiling | What happens when you hit it |
| --- | --- | --- |
| Write concurrency | One fenced writer per Place | Strict serializability within one Place; unrelated write streams contend on the same writer unless split into separate Places |
| Uncovered journal (`journal_limit`) | 256 MiB default | Writes above the limit return `Refused(Journal(..))` until `store.checkpoint` publishes a new `MANIFEST` cut |
| Single commit payload | 16,777,280 B (`FRAME_LIMIT` minus 16 B head) | Larger commits return `Limit(Transaction)` before publishing |
| `Memory` collections | Bounded by `resident_limit` | Move large tables, logs, or indexes to `Tiered` residency (`store.set_residency`) so cold 4 KiB pages spill to disk or S3 under an explicit cache budget |
| Multi-tenant blast radius | Single process / single Store | Packing multiple Places into one process shares side channels; different customers belong in separate OS processes |

When one table outgrows RAM, switch that collection to `Tiered` residency on `Directory` or `Bucket` storage rather than sharding prematurely. Split into multiple Places when write throughput must scale across independent tenants, accounts, or rooms, when tenants need isolated failure domains or budgets, or when data must live on different hosts.

## Multi-tenant partitioning: Place Classes and `tenants@1`

Instead of provisioning databases by hand, a Hub Place creates and manages child Places programmatically through a `Places` capability bound to a **Place Class** (`docs/spec/launch.md`, `core/core/places.hirsel`).

An operator approves the class once in the Hub's deploy decision: its template recipe, its child grants, its memory/step bounds, and its retirement policy. The Hub then creates or removes children through ordinary calls:

- `places.ensure(p, key, seed)` registers a child Place in one catalog commit and returns `Created` or `Exists`. The child's identity is an HMAC of `key` under a per-class secret; children open no public socket of their own and are reached through the Front at `/place/<PlaceKey>/hirsel*`.
- `places.ensure_only(p)` attenuates a `Places` capability so a helper can ensure children without removing them.
- `places.remove(p, key, expected)` retires a child permanently (`Gone` afterwards; on Bucket-seated children with `retire: Delete`, Store installs a permanent `PlaceTombstone` before sweeping objects).

The [`hirsel.ai/tenants@1`](/docs/spec/tenants/) package layers a complete multi-tenant control plane on top of Place Classes:

- `TEN-1` and `TEN-2` map application tenant keys and epochs to `Reach` records in a Hub directory.
- `TEN-3` tracks lifecycle states (`Creating`, `Active`, `Suspended`, `Removed`). Suspending a tenant withholds its `Reach` while keeping its Store intact.
- `TEN-4` and `TEN-5` drive `places.ensure` and `places.remove` through durable steps and reconcile drift between the directory table and the live class.
- `TEN-7` checks `Active` membership in the Hub before routing or handling calls from a child.
- `TEN-8` rolls a new template across tenant Places in bounded pages (`Upgrade(template, fates)`), recording per-tenant refusals without halting the rest of the rollout.

Bucket-backed Fleet placement and Open Place Classes are implemented. Use an operator-approved class to admit `places.publish` and `places.upgrade` for user-authored code. Multi-host Fleet remains in preview. See the [Fleet specification](/docs/spec/fleet/#flt-10-a-host-runs-a-bucket-backed-place) and [Launch specification](/docs/spec/launch/).

## Cross-Place calls, Rooms, pools, and why not 2PC

Places communicate through explicit, bounded boundaries rather than shared memory or distributed transactions.

### Hub, ChildCall, Room, and pack pools

A Hub calls child Places with `places.child_call[A, R]`, and a child calls back into its Hub with `places.hub_call[A, R]`. Both sides exchange typed codec payloads (`HubBindings`, `HubTicket`) verified under the target Place's own `Caller` policy.

Alongside durable Store tables, `runner.room` provides ephemeral pub/sub presence and messaging channels scoped by a `query_as` admission view (`GrantSet`) and funded out of session memory. Rooms carry live presence, cursors, or signaling without writing transient churn to the Store journal.

Same-owner class children can share a pack host process (`ScopedPool` and pooled class partition bounds via `PoolId`), cutting per-Place overhead to ~777 KiB PSS and ~9.4 FDs (see [Benchmarks](/docs/benchmarks/#memory-per-place-and-wake-latency)). Different customers still run in separate OS processes so memory and timing side channels stay isolated.

### Why Hirsel has no cross-Place 2PC

`store.run` takes one `Db`. Hirsel deliberately omits distributed two-phase commit across Places because 2PC couples one Place's write availability to every participant's network latency and crash recovery.

Instead, multi-Place workflows compose atomic single-Place commits with two patterns:

1. **Durable outbox.** A transaction writes its domain state and an outbox row (or trigger) in one atomic commit. After `store.durable`, a granted worker dispatches the cross-Place call with an idempotency key derived from `(run, step)` and deletes the outbox row once the target acknowledges.
2. **Reservations and compensation.** Multi-party operations such as marketplace splits reserve funds or inventory on each participant Place, commit a coordinator decision, and settle or release legs idempotently. You can break this live in your browser by killing hosts mid-split and dropping phase replies while checking money conservation in the [Payment Ledger](/gallery/payment-ledger/) and [Workflow Engine](/gallery/workflow-engine/) Wasm simulators.

## Exact-version forks

Label a parent commit with `store.mark_version(mut tx, labels, key)`. From a read snapshot, call
`runner.fork_at(p, parent_key, reader, snap, labels, key)` to resolve that label to a `places.CutId`.
Provision the child with `places.ensure_from(p, child_key, seed, parent_key, expected_source, Cut(cut), request_id)`.
`Cut(cut)` selects `ForkAt::Cut`. See [Place Store](/docs/place-store/#cross-place-exact-version-forks) for the return values and selectors.

The child receives a separately resealed copy of the selected data with its own Store identity and commit history. Inherited intents stay inert, so a fork cannot send on or fence its origin's call streams.

## Bare-box Fleet: enroll, deploy, and live moves

Fleet runs Places on ordinary Linux servers or VMs you control, with no Kubernetes control plane and no cloud-vendor lock-in.

1. **Bootstrap a host.** Install the platform host and launcher (`sudo hirsel up`) and follow [Deploy](/docs/deploy/) to create an operator context (`hirsel login HOST --invitation FILE`) and deploy a Place (`hirsel deploy .`).
2. **Enroll hosts in a Fleet.** Mint a single-use token with `hirsel fleet invite --state DIR` and join the new host with `sudo hirsel up --join TOKEN`. The invitation pins the Fleet and its bucket coordinates. Control traffic rides over a pinned link; inter-host compute uses a separate pinned QUIC connection (`hirsel-compute-1`) with explicit egress burst caps (`COMP-10`) so compute traffic cannot starve control packets.
3. **Move Places without clock leases (`FLT-2`).** On an `objects@1` Bucket Store, every writer claim carries a `ClaimAuth` precondition (`expect: (epoch, holder)`, `class: Permit | Continue | Adopt`) and writes a 49-byte `ORIGIN` frame atomically via S3 conditional PUT (`If-Match: <ETag>`). Fleet writes a durable move permit before telling the destination host to claim, and settles uncertain moves with one read-only `head` GET (`store.settle_permit`). Rule F1 admits at most one predecessor per open permit set, and the [Fleet kernel model](../core/programs/fleet_kernel/move_world.hirsel) checks the production reducer against the executable FLT-2 specification on every bounded transition. [`FleetMoveVeil.lean`](../proofs/fleet/FleetMoveVeil.lean) proves the abstract fencing protocol for unbounded nodes and epochs.

Because fencing rests on object-store conditional writes rather than wall-clock leases, a stalled writer or clock skew cannot let a former holder claim or advance the head. If the Fleet control plane goes unreachable, Places that are already placed keep serving reads and writes under their durable tenure; only new placements and moves wait for the control plane to return.
