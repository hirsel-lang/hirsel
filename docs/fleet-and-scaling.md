# Fleet and scaling

A single Place is strictly serializable: one fenced writer processes commits in a single total order over its own embedded Store. That design removes distributed locks and cross-host coordination from the hot path, and it also sets a clear boundary. This guide explains where a single Place stops, how to partition across many Places with Place Classes and `hirsel.ai/tenants@1`, how cross-Place coordination replaces 2PC, and how Fleet moves Places across hosts without clock leases.

## Where one Place's ceiling sits

Every Place owns one Store writer, one commit history, and explicit resource bounds documented in [Place Store](place-store.md#hard-limits-and-thresholds):

| Boundary | Default or hard ceiling | What happens when you hit it |
| --- | --- | --- |
| Write concurrency | One fenced writer per Place | Strict serializability within one Place; unrelated write streams contend on the same writer unless split into separate Places |
| Uncovered journal (`journal_limit`) | `checkpoint_bytes` + effective frame limit (default `checkpoint_bytes` = `min(16 MiB, pack_bytes, share / 16)`) | Writes above the limit return `Refused(Journal(..))` until `store.checkpoint` publishes a new `MANIFEST` cut |
| Single commit payload | 16,777,280 B (`FRAME_LIMIT` minus 16 B head) | Larger commits return `Limit(Transaction)` before publishing |
| `Memory` collections | Bounded by `resident_limit` | Move large tables, logs, or indexes to `Tiered` residency (`store.set_residency`) so cold 4 KiB pages spill to disk or S3 under an explicit cache budget |
| Multi-tenant blast radius | Single process / single Store | Packing multiple Places into one process shares side channels; different customers belong in separate OS processes |

When one table outgrows RAM, switch that collection to `Tiered` residency on `Directory` or `Bucket` storage rather than sharding prematurely. Split into multiple Places when write throughput must scale across independent tenants, accounts, or rooms, when tenants need isolated failure domains or budgets, or when data must live on different hosts.

## Multi-tenant partitioning: Place Classes and `tenants@1`

A [Place class](spec/launch.md#place-classes) is a configuration approved for
an App installation. Its holders share a namespace, a budget and the Places
registered under it. A hosted program can hold `Places` without running a
Place itself. The operator approves the code or publication limit, grants,
class room, resources and optional wildcard site.

- `places.ensure(p, key, seed, template, intent)` registers a Place and
  returns `Created` or `Exists`. A new key gets a random birth. Repeating the
  same request keeps the birth and costs no extra slot.
- A Place can stay private and receive a scoped call or link. A holder with
  `Control` can publish the birth with `places.expose`. Use `places.endpoint`
  to resolve the current origin, `https://<birth>.<suffix>`. The site bounds
  HTTP, Wire and wake. The Place checks credentials.
- `places.ensure_only(p)` lets a helper ensure Places without removing them.
- `places.remove(p, key, expected, intent)` retires that birth permanently.
  On a Bucket seat with `retire: Delete`, Store installs a permanent
  `PlaceTombstone` before sweeping objects.

The [`hirsel.ai/tenants@1`](spec/tenants.md) package layers a complete multi-tenant control plane on top of Place Classes:

- `TEN-1` and `TEN-2` map application tenant keys and epochs to `Reach` records in an application directory.
- `TEN-3` tracks lifecycle states (`Creating`, `Active`, `Suspended`, `Removed`). Suspending a tenant withholds its `Reach` while keeping its Store intact.
- `TEN-4` and `TEN-5` drive `places.ensure` and `places.remove` through durable steps and reconcile drift between the directory table and the live class.
- `TEN-7` checks `Active` membership in that directory before routing or handling calls from a tenant Place.
- `TEN-8` rolls a new template across tenant Places in bounded pages (`Upgrade(template, fates)`), recording per-tenant refusals without halting the rest of the rollout.

For a bucket-backed Place, use an operator-approved Published class to admit `places.publish` and `places.upgrade` for user-authored code. See the [Fleet specification](spec/fleet.md#flt-10-a-host-runs-a-bucket-backed-place) and [Launch specification](spec/launch.md).

## Cross-Place calls, Rooms, pools, and why not 2PC

Places communicate through explicit, bounded boundaries rather than shared memory or distributed transactions.

### References, Room, and pack pools

One Place calls an entry of another through a `places.Ref[A, R]` and `places.call`. The reference names one birth, so a call never reaches a newer Place under the same key.

Alongside durable Store tables, `runner.room` provides ephemeral pub/sub presence and messaging channels scoped by a `query_as` admission view (`GrantSet`) and funded out of session memory. Rooms carry live presence, cursors, or signaling without writing transient churn to the Store journal.

Places under the same approved pool policy can share a pack host process (`ScopedPool` and pooled class partition bounds via `PoolId`), cutting per-Place overhead dramatically (see [Benchmarks](https://hirsel.ai/docs/benchmarks/) and [hirsel-lang/benchmarks](https://github.com/hirsel-lang/benchmarks)). Different customers still run in separate OS processes so memory and timing side channels stay isolated.

### Why Hirsel has no cross-Place 2PC

`store.run` takes one `Db`. Hirsel deliberately omits distributed two-phase commit across Places because 2PC couples one Place's write availability to every participant's network latency and crash recovery.

Instead, multi-Place workflows compose atomic single-Place commits with two patterns:

1. **Durable outbox.** A transaction writes its domain state and an outbox row (or trigger) in one atomic commit. After `store.durable`, a granted worker dispatches the cross-Place call with an idempotency key derived from `(run, step)` and deletes the outbox row once the target acknowledges.
2. **Reservations and compensation.** Multi-party operations such as marketplace splits reserve funds or inventory on each participant Place, commit a coordinator decision, and settle or release legs idempotently. You can break this live in your browser by killing hosts mid-split and dropping phase replies while checking money conservation in the [Payment Ledger](https://hirsel.ai/gallery/payment-ledger/) and [Workflow Engine](https://hirsel.ai/gallery/workflow-engine/) Wasm simulators.

## Exact-version forks

Label a source commit with `store.mark_version(mut tx, labels, key)`. From a read snapshot, call
`runner.fork_at(p, source_key, expected_source, request_id, reader, snap, labels, key)` to resolve that label to a `places.CutId`.
Provision the destination with `places.ensure_from(p, destination_key, seed, source_key, expected_source, Cut(cut), intent)`.
`Cut(cut)` selects `ForkAt::Cut`. See [Place Store](place-store.md#cross-place-exact-version-forks) for the return values and selectors.

The destination receives a separately resealed copy of the selected data with its own Store identity and commit history. Inherited intents stay inert, so a fork cannot send on or fence its origin's call streams.

## Bare-box Fleet: found, enroll, place and drain

Fleet is self-hosted. Start on one host or run Places across several hosts you control. The [deployment guide](DEPLOY.md) covers host requirements and setup.

### Choose the bucket before founding

The first start decides where the Fleet's Places live, and nothing converts it later.

- **One host.** `sudo hirsel up` with no Fleet settings starts `hirsel-state.service`, a loopback bucket (`hirsel-fleet-bucket.service`) under `STATE/bucket` with `fsync` enabled, a controller (`hirsel-fleet-control.service`) on `127.0.0.1:7443`, and `hirsel.service`, then founds node 1 on them. Pass `--recovery-recipient HEX` to seal the host vault to an off-box X25519 public key, or let `up` create `/etc/hirsel/recovery.key` (`root:root`, `0400`) on first install and copy that file off the machine. Bucket and controller credentials (`fleet_bucket`, `fleet_control_write`) are generated once and stored sealed in `STATE/sealed`. An invitation minted on this host carries loopback coordinates, which no other host can reach. This Fleet stays on one host.
- **Several hosts.** Found on an external S3 bucket that every host can reach. Fleet requires only standard S3 object operations (`GetObject`, `PutObject`, `DeleteObject`, `HeadObject`, `ListObjectsV2`), strong read-after-write consistency, and conditional PUT (`If-Match` / `If-None-Match` for fenced `ORIGIN` claims and move permits), so AWS S3 as well as S3-compatible providers such as Cloudflare R2, Tigris, MinIO, and Garage work out of the box. Install the `fleet_bucket` and `fleet_control_write` credentials in the host's sealed vault and set the four `HIRSEL_FLEET_BUCKET_*` variables with `systemctl set-environment` (the generated `hirsel-fleet-control.service` unit forwards only those four variables via `PassEnvironment=`; pass any other controller environment overrides via a systemd drop-in). Then run `sudo hirsel up --fleet-listen IP:PORT` with an address the other hosts can route to. The founding start writes the coordinates to `STATE/store`; later starts read them from there. See [Fleet: external bucket](spec/fleet.md#flt-3-control-place-fleet1-and-controller-takeover).

**Recommended production bucket hardening (optional).** Fleet does not require or enforce bucket versioning, lifecycle XML, or per-action IAM restrictions at startup. For production deployments where you want recovery from accidental deletion or a compromised host seat credential, enable bucket versioning on the Fleet bucket with a lifecycle rule that expires noncurrent versions after your chosen retention window and removes expired object delete markers (`ExpiredObjectDeleteMarker`), avoid any lifecycle rule that expires current objects under the Fleet prefix or transitions objects under `PREFIX/code/`, and deny `s3:DeleteObjectVersion`, `s3:PutBucketVersioning`, and `s3:PutLifecycleConfiguration` on the host seat credential (`fleet_bucket`). Fleet sends only plain deletes and never alters bucket configuration, so noncurrent versions stay recoverable until your lifecycle rule purges them.

There is no Directory-to-bucket or loopback-to-external conversion command. To grow a one-host install, found a new Fleet on an external bucket and deploy your Apps to it.

### Enroll hosts

On the controller host, `hirsel fleet invite --state DIR [--failure-domain LABEL]` prints a single-use token. Transfer it privately. On the new host, `sudo hirsel up --join TOKEN` dials the pinned controller and enrolls. `hirsel fleet status --state DIR` lists each node as `serving`, `draining` or `drained` with the Places it holds. Control traffic rides over a pinned link. Inter-host compute uses a separate pinned QUIC connection (`hirsel-compute-2`) with egress burst caps (`COMP-10`), so compute traffic cannot starve control packets.

### Admission, placement and readiness are separate

1. **App admission.** `hirsel op decide` approves the plan in [Deploy](DEPLOY.md), and the catalog admits the App's root groups. Admission does not place a Place on a host.
2. **Placement.** If `hirsel op get` reports the effect `awaiting_store`, the root group is admitted and waits for an operator Placement. A fresh root on a Fleet Bucket host is first held at the `registration` stage: `hirsel fleet review --group NAME --registration OP --place P --node N` records the reviewed seat, `hirsel op decide` approves the registration, and `hirsel fleet place --request-id ID` asks the controller to assign it. `PlacementAccepted` names the chosen node and incarnation. It is a committed verdict, not proof that the group serves. All members of an App live on one node, so the review refuses a node other than the App's. If the release creates Places, approve them for the App next with `hirsel fleet places-approve`, and again when an update changes who creates them or how many. After a `busy` answer or a lost connection, resend the same `hirsel fleet place --request-id ID`.
3. **Readiness.** `hirsel status --group NAME --ready` exits 0 for fresh serving evidence, 1 for a known unready state and 75 when evidence is missing or indeterminate. This is the readiness check.

A durable commit acknowledgement says a write is durable in the Place's Store. It says nothing about whether a group is serving reads. Owed background work does not affect `--ready`; read it from the `owed` list in `hirsel status --group NAME --json`.

### Moves and drain

`hirsel fleet drain NODE --state DIR --wait` closes admission to NODE and prints a receipt. The controller then moves each Place the node holds to an eligible destination: a serving, recently heard host with a free slot. The drain is `completed` only when the node holds no Place, no open permit targets it, and no App name that the controller publishes still leads to it. You can then stop the host. A Place with no eligible destination stays on the node, and the drain stays incomplete. A host that has no release of the App refuses the Place, the Place stays where it is, and `hirsel fleet status` and the drain name the host and the reason. When no other host can take it, `--wait` exits 1 with that reason. After you fix the cause, run the drain again. When a strict majority of a failure domain is suspect, the correlated-disruption breaker freezes drain permits. With `--wait` the command exits 75 when the receipt goes stale or the controller stops answering. Run the same drain again to reread it.

`hirsel fleet drain NODE --end --state DIR` ends a drain. NODE takes Apps again. Moves already permitted finish, and Places that have not moved stay. The controller's own host takes part like any other host: Places can move onto it and off it. See [FLT-4](spec/fleet.md#flt-4-scoped-takeover-barrier-membership-routing-and-drain).

An App's address moves with it. With `STATE/identity/dns.hdata` the controller points one name per App at its host, and changes it only when the new host serves the App with a usable certificate for that name. Make every other name of the App, and a wildcard for each published suffix, a CNAME of that name once. Without the file nothing is published: `hirsel fleet status` lists each web name with the host it must point at and what its certificate waits for. The controller changes only addresses it wrote. If you have a shared record that listed the hosts of the Fleet, it keeps its last addresses, including those of hosts that are gone, until you delete it. Remove the field `record_name` from an older `dns.hdata`. See [App names](spec/fleet.md#flt-4-scoped-takeover-barrier-membership-routing-and-drain).

A move resets the Place's `PlaceSessionStream` sessions, so clients reconnect. When a host is silent for [`host.fleet.host_lost_ms`](launch-settings.md#host-fleet-host-lost-ms), 6 seconds by default, the controller moves its Apps and their Places to other hosts without being asked. A drain needs nothing from the drained node, so draining a dead host gives the same result. A host that comes back later finds its old claims refused. Fleet makes no recovery-time promise. How long a lost host's Places take to serve elsewhere depends on detection windows, destination capacity and the bucket.

Moves use no clock leases (`FLT-2`). On an `objects@1` Bucket Store, every writer claim carries a `ClaimAuth` precondition (`expect: (epoch, holder)`, `class: Permit | Continue | Adopt`) and writes a 49-byte `ORIGIN` frame atomically via S3 conditional PUT (`If-Match: <ETag>`). Fleet writes a durable move permit before telling the destination host to claim, and settles uncertain moves with one read-only `head` GET (`store.settle_permit`). Rule F1 admits at most one predecessor per open permit set, and the [Fleet kernel model](../core/programs/fleet_kernel/move_world.hirsel) checks the production reducer against the executable FLT-2 specification on every bounded transition. [`FleetMoveVeil.lean`](../proofs/fleet/FleetMoveVeil.lean) proves the abstract fencing protocol for unbounded nodes and epochs. A stalled writer or clock skew cannot let a former holder claim or advance the head. If the controller is unreachable, placed Places keep their tenure; new placements, moves and drains wait for it.

### What single-host tests prove

The Fleet laws run the controller and hosts as separate processes on one machine, or as several nodes on loopback addresses, often against a simulated S3 service. They check fencing, move settlement, drain completion, enrollment and deploy delivery. They do not exercise real network partitions, cross-host latency, a provider's conditional writes, DNS propagation or recovery times. Before relying on a multi-host Fleet, rehearse a placement, a drain and a host loss on your own hosts and bucket.
