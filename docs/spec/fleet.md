# Fleet

The [move protocol](#flt-2-move-protocol-claimauth-origin-superseded-settlement-deposed)
defines `ClaimAuth`, `ORIGIN`, `Deposed` and own-claim recovery. See [directory Places](#flt-5-dedicated-directoryk-places-archetype-b)
and [membership and peer links](#membership-and-peer-links) for the built library and cluster mechanisms.

Hirsel Fleet runs multi-machine workloads with the existing `hirsel` launcher and `platform`
host packaged as one single-binary distribution, with no Kubernetes, no second host daemon,
no embedded Raft beside Store and no gossip mesh. The control plane `fleet@1` is an ordinary
standalone durable `Place` on a conditional-write object bucket (`objects@1`). When `fleet@1`
is unreachable, already-placed workloads continue serving and healthy incumbents continue
restarting locally. A client with a cached Place route can contact its holder over
a mutually pinned peer link. The holder serves only under its durable holding tenure at
the requested head epoch. New cross-host grants require the control plane.

## FLT-1: Three workload archetypes

Every Fleet workload maps to one of three archetypes, separated strictly by what fences its
authority:

| Archetype | Workloads | Safety fence | Clock in safety? | Failover / move |
|---|---|---|---|---|
| **A · Durable `Place`** | Databases, sharded KV (`cluster@1`), durable workflows, `fleet@1`, `certs@1`, `Directory[K]` | `objects@1` head CAS (`ClaimAuth` + `ORIGIN` witness) plus the workload's own in-Place fence | **Never** (`STORE-SPEC`) | Whole-Place move via conditioned claim |
| **B · Ephemeral Stateful Unit** | `sfu_cascade` media rooms, volatile S3-FIFO caches (`cache@1`), pub/sub relays | Dedicated `Directory[K]` Place(s): term CAS + drift-bounded lease `W = ceil(L_max * (1 + d) / (1 - d))` | **Yes** — suspend-inclusive elapsed clock (`CLOCK_BOOTTIME` / `mach_continuous_time`) | State reset by contract; new term waits `W` after directory takeover |
| **C · Elastic Remote `Compute`** | Ray/FLAME-style tasks, shuffles, batch and AI jobs, scheduled by the reusable core scheduler (`compute@1`, [compute.md](compute.md)) | Worker-only admission; three retry classes: `pure` ([SEM-8](semantics.md#sem-8-determinism)), `keyed` (receiver-checked idempotency), and `effectful` (inert create, pinned activation, never re-dispatched) | **Never** | Dispatch `(release_id, entry_name, codec_args, bounds)` directly to an admitting worker via [compute.md](compute.md) (never placed by `fleet@1`; never ship functions, [PROG-9](programs.md#prog-9-code-descriptors)) |

## FLT-2: Move protocol (`ClaimAuth`, `ORIGIN`, `Superseded`, settlement, `Deposed`)

### Universal `ClaimAuth`

Every non-genesis `objects@1` writer open (moves, local restarts, installs, serving
candidates, attached-stream janitors and explicit repairs) carries a `ClaimAuth` precondition
in `store.Opening.claim_auth` (STORE-SPEC §12.3 "ClaimAuth"):

```text
pub type Claim: codec + key + shareable + cross { epoch: u64, holder: HolderId }   // holder: { hi: u64, lo: u64 }
pub type ClaimClass: codec + key + shareable + cross = Permit | Continue | Adopt
pub type ClaimAuth: codec + key + shareable + cross { expect: Option[Claim], expect_progress: Option[u64], attempt: AttemptId, class: ClaimClass }   // attempt: { lo: u64, hi: u64 }
```

- **Checked before any write.** The store checks `expect` against the head's `(epoch, holder)`
  on every iteration of the open, before any write, including before any attached-stream
  `Held` row (§12.11). On mismatch it returns `Superseded(actual, origin, progress)` and writes nothing.
  A missing or malformed auth is `Missing("claim_auth")`; there is no default.
- **`Superseded` names the successor and how it claimed.** Whenever an open finds the head
  claimed away from its pair, including on the attached path where it would otherwise return
  `Attached`, the answer is `Superseded(actual, origin, progress)` for a validated successor (the same
  Store at this namespace). The pair, `ORIGIN` and entry sequence come from the same head bytes.
  `ORIGIN` is `None` only at a genesis head.
- **Genesis and Adopt.** Genesis takes only `expect: None` and `expect_progress: None`. `expect: None` is otherwise
  permitted only with `class = Adopt` from an explicit local operator action on a namespace no
  Fleet manages, never from a restart, wake, retry, janitor or remote message. A Runner move
  envelope that carries `Adopt` is refused (RUNNER-SPEC §14.6). An Adopt is pinned to the first
  pair it admits for the rest of that open.
- **Fresh random `holder` per physical open.** Every physical open draws a fresh, private
  random 16-byte `holder`. `attempt` is never used as the holder: `history_write_head` resolves
  `Mismatch` by byte equality, so identical proposals from two physical opens would both be
  `Applied` and create dual writers.

### The `ORIGIN` head frame

The claim's head replace (`H`) writes a 49-byte `ORIGIN` frame (kind `0x00E0`, `MUST = 1`)
atomically with the new `(epoch, holder)` pair. It is part of Store Format 11.

```text
pub type PriorPermit: codec + key + shareable + cross { epoch: u64, attempt: AttemptId }
pub type OriginProof: codec + key + shareable + cross = Permit | Continue(Option[PriorPermit]) | Adopt(Option[PriorPermit])
pub type Origin: codec + key + shareable + cross { epoch: u64, attempt: AttemptId, proof: OriginProof }
```

Wire payload layout (49 bytes, little-endian):

- `epoch: u64`: the epoch installed by this claim; equals `HEAD.epoch`.
- `attempt: [16]`: this claim's attempt identifier.
- `class: u8`: `0 = Permit` (Fleet move), `1 = Continue` (same host: restart, install
  candidate, janitor), `2 = Adopt` (explicit operator open).
- `permit_epoch: u64`: the epoch installed by the latest `Permit` claim in this head's lineage;
  `0` if none.
- `permit_attempt: [16]`: that `Permit`'s attempt; all zero if none.

A `Permit` claim sets the permit fields to its own `epoch` and `attempt`; a `Continue` or
`Adopt` claim copies them from the head it replaces. Every same-epoch head write (advance,
`CLAIM`, cut, settle, direct service, activation install) copies `ORIGIN` byte for byte.
Decoding rules (any violation is `Corrupt`):

- **O1.** `ORIGIN` is present exactly when `HEAD.epoch >= 2`; the genesis head has none.
- **O2.** `MUST = 1` and the payload is exactly 49 bytes.
- **O3.** `ORIGIN.epoch == HEAD.epoch`.
- **O4.** `class <= 2`; a `Permit` has `permit_epoch == epoch` and `permit_attempt == attempt`;
  a `Continue` or `Adopt` has `permit_epoch < epoch`, with an all-zero `permit_attempt` when
  `permit_epoch == 0` and `permit_epoch >= 2` otherwise.

The format change is one-way: a Format 10 binary refuses a Format 11 store `Unsupported(11)`,
and a Format 11 binary refuses a Format 10 store `Unsupported(10)`.

### Read-only settlement and Rule F1

Fleet persists a write-ahead permit row `X { expect: (e, h_A), attempt, target: B }` before
releasing any move command. It settles `X` with `store.settle_permit` (STORE-SPEC §12.3
"HeadView and Permit settlement"), which makes one **fresh** GET of the Place's head through
Fleet's own trusted client, checks that the head is the expected Store at the expected
namespace, and writes nothing:

```text
pub type HeadSettlement: codec + key + shareable + cross = HeadOpen | HeadWon(u64) | HeadDead(Claim)
pub fn settle_permit(mut client: s3.Client, store: StoreId, predecessor: Claim, attempt: AttemptId, op_ms: u64) -> Result[HeadSettlement, Error] waits
```

| Fresh head read | Settlement | Controller action |
|---|---|---|
| `pair == (e, h_A)` | **`HeadOpen`** | `X`'s CAS may still apply. Reading the old pair never cancels `X`. To force progress against a dead target, authorize one bounded recovery contender sharing the same `expect`. |
| `HEAD.epoch <= e` and `pair != (e, h_A)` | **error** (`Corrupt(Regressed)`) | A regressed or sideways head proves nothing about `X`. Close nothing; alert. |
| `origin.permit_epoch == e + 1` and `origin.permit_attempt == X.attempt` | **`HeadWon(e + 1)`** | Close `X` as won. `HEAD.epoch - (e + 1)` counts `B`'s later local `Continue` claims. Any later move names the head's current pair. |
| otherwise (`HEAD.epoch > e`) | **`HeadDead(pair)`** | Epoch `e + 1` went to another claim (`Continue` on `A` or a recovery contender); `X` can never apply. Close `X` as superseded and never resend it. |

- A foreign Store or another namespace is an error and closes nothing. A cached head, a
  follower's view or a caller-supplied `HeadView` never settles a permit.
- `HeadWon` describes a historical claim. It confers no present writer authority: `B` (or its
  successor) restarts with `Continue(expect = the current pair)`.
- `X.attempt` must be unique per permit; Fleet draws it at random when it writes `X`.
- **Rule F1 (single predecessor per open set).** The control transaction that authorizes a
  `Permit` on Place `P` requires that every open attempt on `P` shares the new attempt's
  `expect`. While `X` is open, only `X` and a recovery contender with the same `expect` can
  install a new `Permit`. Fleet settles `X` before authorizing any move from the successor
  pair, and acts on each settlement once.
- While a permit is open, loss of the primary link, an unhealthy target, a cordon,
  revocation or a changed target incarnation allows one recovery permit. Fleet persists
  it before sending the claim. An eligible new incarnation of the target can contend,
  as can another eligible worker or the previous holder itself. Every contender opens
  the Place's Store under its permit, and the head CAS admits one.
- **A refused permit.** A destination that will never start the Place answers its `MoveAsk`
  with a refusal class that `operator.order_refusal_final` calls final (every class but
  `BusyClass` and `StoreClass`). Its link sends the controller
  `MoveRefused(place, generation, reason)`. The controller hears it only from the target of
  an open permit, at its pinned incarnation and the permit's generation, and commits
  `(node, incarnation, reason)` in the Place row. A refusal settles nothing: the permit
  stays open until the head passes its `expect`.
- **Take-back.** A move is spent when each of its open permits was refused or names an
  incarnation its target no longer has, and either one was refused or both permit slots are
  used. While the holder answers, the controller stops sending the spent permits and sends
  the holder a signed `Move` whose claim is `Continue(expect = the permits' expect)`. The
  holder's host then starts the group under its own recorded claim, after stopping a running
  child that holds that pair, and does nothing when its recorded pair is another one. The
  head passes `expect`, so every open permit settles `HeadDead` and no destination can use
  it. The controller's own host receives the order over its catalog's operator socket. A holder that does not answer gets no such order; recovery then goes to an eligible
  host that has not refused. Laws `fleet_refused_move_returns_to_the_controllers_own_host`,
  `fleet_drain_to_a_host_without_the_app_ends`,
  `fleet_refused_move_ends_after_controller_restart`,
  `fleet_target_restarted_twice_does_not_strand_the_move` and
  `holder_takes_its_place_back_under_its_own_continue`.
- A recovery permit takes its primary's generation. Authorizing a permit raises the
  Place's desired generation to the permit's, so every later order of the Place, a
  re-signed one included, takes a generation above every permit's, open or settled.
- The controller's move (`live_control`) is that claim and nothing else. It persists the
  permit, sends the destination `MoveClaim`, and the destination opens the Place's Store
  under `head_auth` of the claim. It repeats the claim after 2 ms, and each later wait is
  twice the one before, up to 50 ms. For a Place deployed as a platform group, the
  controller also sends the destination `Move(place, order, claim, signature)`
  (`live.move_pump`): the group assigned to the permitted host incarnation at the
  permit's generation, the claim as `live.claim_envelope` encodes it (`head_auth` under
  the `store.ClaimAuth` codec), and the Fleet key's signature over `live.move_message`.
  The host's link endpoint passes it unread to the platform host as `MoveAsk`, and the
  host starts the group with that claim as the launch's move envelope and with no other
  (RUNNER-SPEC §14.12.2). Once a start has recorded the Store's pair past the permit's
  expected one, the permit is consumed and is never presented again: every later start of
  the group on that host (process restart, install candidate, recovery) carries
  `Continue(expect = the recorded pair)` under the attempt the host drew when it recorded
  that pair ("Own-claim recovery" below), and the Store copies the permit pair into the
  new head's `ORIGIN`. `live.worker_launch` is the same rule for a `live.Worker`: it
  opens a Place under the `Permit` or `Continue` in a launch's envelope and opens nothing
  for an empty one. Law `fleet_move_deposes_previous_holder` moves a deployed Place to a
  node that runs a platform host and whose worker opens only through `worker_launch`;
  law `fleet_moved_place_restarts_under_continue` then restarts the Place there and serves
  it under the host's `Continue`. The controller changes a Place's holder only on a
  `place_head` read of its own: a destination's word that it opened is a prompt to read,
  never evidence. The previous holder is told nothing. Its next commit is refused by the
  Store, or its own periodic head read names another pair, and it stops serving the
  Place. No rows travel between hosts: the successor reads the Store the head names.
  No warm set travels either: the successor's pager reads the Store's own `warm` hint and
  fetches the packs that were hot on the previous holder (STORE-SPEC §13.2 "Warm hints").
  The move message is unchanged, and a move whose previous holder is gone warms the same way.
- A controller row binds to a Place's Store at the first head read after assignment, and
  the Place cannot move (`NoHead`) until then. An unbound Place is hot ("Cold and hot Places" below),
  so the controller reads its head each period until it binds.

### Kernel identifiers on the head

The move kernel names holders and attempts as `Id16 { lo, hi }`. Module `live` of the `fleet`
package carries them to and from the Place's head:

```text
pub fn head_claim(pair: move_kernel.HeadPair) -> store.Claim
pub fn head_auth(auth: move_kernel.ClaimAuth) -> store.ClaimAuth
pub fn place_head(mut client: s3.Client, expect: Option[store.StoreId], op_ms: u64) -> Result[(store.StoreId, move_kernel.HeadView), store.Error] waits
```

- A holder is `hi` then `lo`, each little-endian, the order of the head pair. An attempt is
  `lo` then `hi`, the order of the `ORIGIN` frame.
- The target host opens the Place's Store with `head_auth` of the claim the kernel issued in
  `IssueClaim`, as `runner.BucketBacking.claim_auth` or the move envelope.
- `place_head` is one `store.head_view` GET. The controller records the `StoreId` of the
  genesis read and passes it as `expect` on every later read. The kernel settles its open
  permits from the result as a `HeadRead` event, by the settlement table above.
- A Runner-served Place moves this way while its previous holder still serves: the previous
  holder's next commit is not acknowledged, and its restart under its own pair ends `Deposed`.

### Deposed end cause

Runner adds one end cause, `Deposed(store.Claim, Option[store.Origin])`, answered to the host
as `PlaceDeposed(claim, origin)`. Only an open refused `Superseded(actual, origin, progress)` ends
`Deposed(actual, origin)`, because only it names the successor. A running writer's `Fenced(e)`
names no holder and stays an ordinary error; the host's next launch with the same auth is
refused `Superseded` before any write and ends `Deposed`. On `PlaceDeposed` the platform
applies the own-claim rule below: it either records the head's pair as the group's own, or
parks the assignment and starts no restart. Even if the end report is lost, a retry still
names the old `expect`, is refused again with the same pair and `ORIGIN`, and reaches the same
decision.

A Place on a Fleet journal is refused earlier, before its Store is opened. When the head that the
janitor observed is another pair than the start's claim names and its `ORIGIN` is not the host's
own, the Catalog refuses the bind and parks the group with the same `Deposed` cause. A refused
bind on the host's own head is retried. A parked group with nothing running accepts the next
`Permit` and starts under it; a group that is still running or starting answers it `Busy`. Law
`moved_away_group_parks_until_a_permit_returns_it`.

### Own-claim recovery (the claim window)

A start claims the head before the host records its `PlaceOpened`. If
the child, the host or the machine is lost in between, the head is at `(e + 1, h')` while the
host's row still names `(e, h)`. The next start is refused `Superseded`. The pair alone cannot
tell the host's own lost claim from a successor's on another host, so the host decides from
the attempt in `ORIGIN`.

**The group's claim.** A group's row holds exactly one claim, and every serving start of the
group presents it and nothing else:

- the move's `Permit`, as Fleet issued it, until the host records a pair past the permit's
  expected one (`GroupRow.moved`);
- otherwise `Continue(expect = the recorded pair, attempt = a)`, where `a` is 16 bytes the
  host draws from `Random` in the transaction that records the pair (`GroupRow.store_claim`,
  a `RecordedClaim`). Every start over that pair carries the same `a`, as every start
  under one permit carries the permit's attempt. Holders stay fresh per physical open, so two
  starts with one attempt never write equal head bytes.

**The janitor's claim.** A host's stream janitor (STORE-SPEC §12.11.6) opens and closes a
Place of one of the host's groups, so its open is a claim of that group and presents the
group's claim like a start:

- for an ask over the pair on the group's row, while the row's claim is a `Continue`, the
  janitor opens with `Continue(expect = that pair, attempt = a)`, the row's own attempt
  (`platform.janitor_attempt`);
- for any other ask (the row holds a `Permit`, no pair, or a pair other than the ask's) the
  host has no attempt for that ask. A Fleet host may first recover its own claim from
  the verified head as described under the seat's journal slot. It then checks the row
  again. The in-process host drops the ask until a start settles the row.

The host that owns a stream service drives this: the in-process host drains the service's
asks at its idle poll and carries out those of its own groups that have no child
(RUNNER-SPEC §14.9 "The stream janitor"). On a Fleet host the
[journal helper](#the-seats-journal-slot) owns the service and takes the row's attempt
from the catalog host.

The janitor records nothing on the row. When it wins `(e + 1, h_j)`, the head's `ORIGIN`
names class `Continue` and `a`, so the group's next start, refused over `(e, h)`, adopts
`(e + 1, h_j)` by the rule below and the start after it serves. Until then the row still
names `(e, h)`, so the janitor has no claim over `(e + 1, h_j)` and cannot claim twice past
one recorded pair.

Decision (9068, reversible: text and one parameter). Three shapes were weighed. (a) The
janitor presents the row's attempt, as above: no new write, no new state, and the janitor
needs its host to pass 16 bytes. (b) The janitor draws its own attempt and its win is
recorded on the row: the head CAS is a bucket write and the row a catalog write, so they
cannot share a transaction, and a janitor lost between the two leaves the same parked
group, which only (a) would then recover. (c) The host adopts any `Continue` head one epoch
past its pair: that is Race 2's moved-and-restarted head, so it is unsafe. (a) is the end
state: one claim per group, presented by every opener of the group's Place.

The attempt is not derived from the group's incarnation and generation, or from any other
counter. Two hosts that each run group `a` at incarnation 1 count the same generations, so
derived attempts would be equal on both.

**The rule.** When a start that presented claim `c` reports
`PlaceDeposed(claim, Some(origin))`, the host adopts the pair only when both hold:

- the class of `origin.proof` is `c.class`;
- `origin.attempt == c.attempt`.

The Store ID was already checked by the open (`o.expect`, RUNNER-SPEC §14.5), and a head of
another Store is `Foreign`, never `Superseded`. To adopt, one host transaction rechecks the
group's incarnation and that the row's claim is still `c`, records `claim` as the
group's pair for that start's generation, draws a fresh attempt for it, and clears a `Permit`
the pair is past. The start's end then launches the next generation at once under
`Continue(expect = (epoch, holder))`. The refused start is not counted unsuccessful
(RUNNER-SPEC §14.5): it reported what the lost `PlaceOpened` would have. Anything else parks
`Deposed`, including `origin = None`, and only a fresh `Permit` from the controller or an
operator action moves the group again.

Adopting writes nothing to the bucket and grants nothing. It changes only the pair the host's
next `Continue` expects, and the head CAS still decides that claim.

**Why it is safe.** Assume attempts are unique: Fleet draws one per permit and hands a permit
to one node; a host draws one per recorded pair and keeps it in its catalog. Hosts present
only the claim on their row.

- **I1.** A head whose `ORIGIN` names attempt `x` was installed at `ORIGIN.epoch` by a claim
  that carried `x`, and no claim has applied since. A claim writes `ORIGIN` with its own
  attempt and the new epoch, same-epoch writes copy it byte for byte, and
  `ORIGIN.epoch == HEAD.epoch` (O3).
- **I2.** Every pair on a host's row was installed by a claim of that host's own start or
  janitor of that group. A pair enters the row from a start's `PlaceOpened`, which reports
  the claim that start made, or by the rule. By I1 and uniqueness the rule admits only a
  head that a start or the janitor of this group on this host installed with `c`, and that
  no one has claimed since.
- **I3.** So a `Continue` from a host, a start's or its janitor's, replaces only a pair
  that host's own start or janitor installed.
  A pair installed on another host is replaced only under a `Permit`, which Fleet alone
  issues under Rule F1.

An adoption therefore reaches the state the host would hold had the lost `PlaceOpened` been
recorded just before the child ended. Every later step is one that the execution without the
crash also allows. By I1 the adopted epoch is `c.expect.epoch + 1`: a refused start writes
nothing, so the head moves at most one of the host's own claims past the recorded pair.

- **Race 2 (a moved Place).** After `B` won `(e + 1, h_B)` under permit `X`, the head's
  `ORIGIN` names `X.attempt` with class `Permit`, and after `B`'s restarts it names an attempt
  `B` drew. `A`'s row holds a `Continue` with an attempt `A` drew, or a permit that is not
  `X`. Neither matches, at any later epoch, so `A` parks.
- **Race 1.** `B`'s delayed permit `X` meets `C`'s head, whose `ORIGIN` names `C`'s permit.
  `B` parks. If `B`'s own earlier start under `X` installed the head and nothing has claimed
  since, the rule adopts it; that is the case `settle_permit` answers `HeadWon(e + 1)`.
- **Race 3 (the janitor).** A janitor presents `Continue(expect = (e, h_A), a)` from its
  host's row and adopts nothing itself. Refused `Superseded`, it writes nothing, as before.
  The attempt opens nothing by itself: the head CAS admits the claim only while the head is
  still `(e, h_A)`, a pair `A`'s own start or janitor installed (I2), so on a Place that
  moved the janitor is refused whatever attempt it carries. A deposed `A` cannot use `a` to
  take the Place back either: `A` adopts only a head whose `ORIGIN` names `a`, and a head
  names `a` only when a claim carrying `a` installed it over `(e, h_A)`. `B`'s permit head
  and every head after it name `X.attempt` or an attempt `B` drew (Race 2), and `a` never
  leaves `A`'s catalog and `A`'s own opens, so `A` parks. That is the law *Moved Place never
  reclaimed*.
- **A janitor and a start at once.** Both present `Continue(expect = (e, h), a)` with fresh
  holders. The head CAS admits one. A refused janitor writes nothing; a refused start
  reports an `ORIGIN` naming `a` and the host adopts the janitor's pair, the same outcome
  as its own lost claim.
- **Race 4 and settlement.** The rule reads the head and changes no head bytes.
  `settle_permit` reads `permit_epoch` and `permit_attempt`, which a `Continue` copies.
- **A permit issued in the window.** Fleet may authorize `X'` over `(e + 1, h')` while the
  host has not yet adopted it. `X'` and the host's `Continue` then share one `expect` and the
  head CAS admits one: the loser is `HeadDead`, or `Superseded` by a `Permit` that is not its
  own, which parks.
- **Host restart and reboot.** The claim is a catalog row, so it survives a host restart, a
  launcher loss and a reboot, and the next host incarnation applies the same rule. The node
  incarnation is not part of the attempt, so its reuse cannot matter.
- **A lost catalog** has no row and no attempt. The host adopts nothing and opens the Store
  only under a new `Permit` or an operator's `Adopt`.
- **A catalog restored from an older copy** holds an older pair and its attempt. The rule
  matches only while the head is still at the epoch that attempt installed, where adopting
  is correct. Past it, the head names a later attempt the copy does not hold, and the group
  parks.

**Laws**, as cases in `core/programs/fleet/move_laws.hirsel` beside
`fleet_moved_place_restarts_under_continue`, with the Store half in L101
(`bucket_claim_auth_laws.hirsel`):

- *Window recovered.* A moved Place's restart claims epoch 3 and its `PlaceOpened` never
  reaches the host. The next start is refused and reports the head's `ORIGIN`; the host
  adopts `(3, h')`; the start after it claims epoch 4 with class `Continue` and permit pair
  `(2, the move's attempt)`, and every key acknowledged before the crash reads back there.
  The same holds when the lost report is the move's first start under its `Permit`
  (adopted at epoch 2, served at epoch 3).
- *Moved Place never reclaimed.* Node 1 and node 2 both run group `a` at incarnation 1 with
  equal generation counters. After the move to node 2 and one restart there (head at epoch 3,
  class `Continue`), node 1's start is refused, parks `Deposed`, issues no PUT, and the head
  is byte-identical afterwards.
- *L101.* The `ORIGIN` in cases (a), (b) and (e)'s `Superseded` equals the `ORIGIN` of the
  head the refusal read.
- *Janitor's claim adopted* (`fleet_force_end_releases_stream_pin`). A force-ended
  Place keeps its acknowledged batch through a helper restart. If a replacement
  helper dies after winning Continue and before settle, the catalog adopts its
  pair. Cleanup releases the pin, and a later start serves the acknowledged value.

### Takeover recovery (a head that names a host serving nothing)

A destination's claim is the head CAS followed by the workload's takeover transaction (for a
`Directory[K]` Place, the directory epoch bump that starts the D4 quarantine) and the start
of serving. If the transaction fails, or the destination's process ends at any point after
the CAS, the head names the destination's pair and no host serves the Place. The permit
settles `HeadWon`, so its claim is never sent again, and the head belongs to the destination,
so no other host may continue it. A Place's first holder whose process ends before any move
leaves the same state: the genesis head names its pair and no host serves the Place.

**The rule.** The host the head names continues the head its own open installed, and serves
one epoch later. Nothing is reverted and nothing is recorded: the head is the record of whose
it is.

- **A head's claim name** is its `ORIGIN.attempt`. A genesis head has no `ORIGIN`, and its
  claim name is the holder of its pair, which the genesis open drew. A `Continue` of a
  genesis head therefore carries that holder as its attempt, and the head it installs has
  an `ORIGIN` with the same name (class `Continue`, permit pair `(0, zero)`). The rule
  below reads only the claim name, so it has no genesis case.
- **A group Place** is restarted by its platform host. The child's end starts the group
  again, and "Own-claim recovery" above turns the refused repeat of the claim into a
  `Continue` over the head it installed.
- **A Place a `live.Worker` opened** has no host and no Order, so the controller prompts it,
  and such a Place is never cold. While it is bound and has no open permit, the controller
  repeats to the incumbent node, at the incarnation the roster holds for it,
  `MoveClaim(place, Continue { expect: the last-read pair, attempt: the last-read head's claim name }, incarnation)`.
  The datagram is derived from the committed row on each pump and stored nowhere, so a
  restarted controller sends the same one. A Place that has an Order is sent no `Continue`:
  its host restarts it.
- **The worker's answer.** A worker that serves the Place does nothing. A worker that
  serves nothing reads the head once and continues only when the head's claim name equals
  the claim's attempt. It then opens the Store under `Continue(expect = the pair it read,
  attempt = that same attempt)`, runs the takeover transaction and serves. `expect` in the
  datagram is only what the controller last read: the head the worker reads decides.
- **No slot is charged.** The slots a worker offers bound the permits the controller
  issues to its node (FLT-4 "Destination choice"), and the controller already charges the
  node one slot for the Place the head names it holder of. A `Continue` admits nothing,
  so the worker continues whatever it offers. A process that comes back offering fewer
  slots than the Places whose heads name it serves them all and is issued no permit;
  an operator sheds the excess by moving Places off it.
- **The epoch.** The Place is served at the pair that `Continue` installs, one epoch past
  the pair the worker read (`e + 2` after a move that won `e + 1`, 2 after genesis). After
  a move its `ORIGIN` has class `Continue`, the permit's attempt, and the permit pair
  `(e + 1, the permit's attempt)`.
- **The controller reads a Place's head itself** and needs no word from the holder: a
  group's restart on its platform host sends the controller nothing, and a datagram can be
  lost. It reads a hot Place's head each period while the Place is unbound, has an open
  permit or has no Order. It reads a Place's head before it issues a permit for it. It reads
  each cold Place's head once per sweep. It records the pair it reads. The recorded pair of a
  cold Place can trail the head by one sweep, and nothing is admitted on it: a **move**
  permit is issued only over a pair read in the same step; a recovery permit carries the
  `expect` of the move permit it recovers and reads nothing; a failed read issues none
  (`NoHead`), and the Store refuses a claim over any other pair. `MoveOpened` is the word of
  an open permit's target and of no one else.
- **A takeover that partly committed.** The takeover transaction is one Store transaction
  and runs again in full, whether or not the lost one committed. A second directory epoch
  bump restarts the quarantine and only delays grants. Because the `Continue` keeps the
  attempt, the head it installs names the same attempt, so a failure after that CAS is
  continued by the next prompt in the same way. A worker records that it holds a Place only
  after the transaction is durable, so a transaction that fails in a process that lives on
  leaves the worker where a new process starts: holding nothing, and answering the next
  prompt. That case has no law of its own, since only a fault hook in the loopback bucket
  could reach it and it has no state the ended-process law lacks.

**Why it is safe.** By I1 a head whose `ORIGIN` names attempt `x` was installed by a claim
that carried `x`, and no claim has applied since. A permit's attempt is handed to one node,
and only that node continues under it, so the worker replaces only a pair its own node
installed (I3). A head named by a genesis holder is the genesis head or a `Continue` of it,
since every `Permit` installs its own attempt: no move has taken the Place from the node the
controller assigned it to, and the controller sends that name to no other node. A `Permit`
that Fleet authorizes in the window shares the worker's `expect` and the head CAS admits one;
if the `Permit` wins, the head names it and the worker does nothing. A claim whose attempt
the head does not name changes nothing, and neither does one a peer other than the
controller sent.

**The previous open's reads.** A `Continue` replaces only an open of the same node, and a
worker that still serves is never prompted to make one, so the open it replaces belongs to
a process that ended or to an earlier incarnation, which clients cannot reach: a request
travels on the link pinned to the node's current incarnation. No reader therefore sees the
replaced epoch, and the rule adds no read fence. A holder a `Permit` deposed is different
and unchanged: its writes are refused at the head, and it answers reads at its own epoch,
labelled with that epoch, until its next head read.

#### Cold and hot Places

The controller holds a Place in memory only while it owes the Place work.

- **Cold.** A cold Place is its rows in `fleet@1` and nothing else. The controller holds no
  entry, client, timer or queue entry for it, sends it nothing and reads its head only in the
  sweep. A route asked for a cold Place is answered from its row. It names the recorded
  epoch, which can trail the head by one sweep.
- **Hot.** A Place is hot while any of these holds: it has no Order; its holder is
  `Draining`; its Order is unanswered; its row is unbound; one of its head reads is in
  flight; it has an open permit. A Place under removal is neither: its removal rows drive it.
- **Loading.** Any handler that reads or writes a Place's row loads the committed row first.
  These load a cold Place: an Order answer, `MoveOpened`, an operator move, Placement or
  restore, its holder turning `Draining`, and a sweep read that differs from the row. A
  removal needs no load. `Registration` and `MoveReport` are per node and load nothing.
- **Eviction.** At the end of each controller turn, a hot Place for which none of the six
  conditions holds becomes cold. The test and the eviction are one step in the task that owns
  the controller's state. Eviction drops copies of committed rows and resend timers, so a
  Place evicted and loaded again is in the state a controller restart leaves it in. No rule
  of this section depends on a Place being hot.
- **The sweep.** One scheduler steps all work that no event drives. It reads cold Places'
  heads in Place order from a cursor, [`fleet.control.cold_heads_per_s`](../operator-settings.md#fleet-control-cold-heads-per-s)
  in all, at most [`fleet.control.background`](../operator-settings.md#fleet-control-background)
  at once. A read that equals the row changes nothing and loads nothing. A read that differs
  loads the Place and is applied as any head read. One sweep takes the number of cold Places
  divided by the rate. At 0 the sweep is off: the recorded pair of a cold Place is then
  refreshed only by an event that reads its head, and every rule still holds.
- **Head clients.** The controller keeps at most
  [`fleet.control.head_clients`](../operator-settings.md#fleet-control-head-clients) reader
  clients and one more for reads a handler makes itself, and retargets them per read. It
  starts none per Place and none at its own start.
- **Counts.** Per node the controller keeps how many Places the node holds, how many open
  permits target it, and the sum the destination choice charges. They are built once at start
  and adjusted at each commit of a Place row. Loading and evicting do not change them.
- **Drain.** When a member turns `Draining` the controller loads every Place it holds, a
  bounded number of rows per turn, and moves them as FLT-4 gives. The drain record counts
  every Place the node holds and lists at most 1,024 of them, those with a transfer first.

Laws, as cases in `core/programs/fleet/move_laws.hirsel`, `core/programs/fleet/move_deploy_laws.hirsel`
and `core/programs/fleet/move_network_laws.hirsel`:

- `fleet_failed_takeover_is_continued` moves a Place by the controller's claim, ends the
  destination's process once it holds the moved head, and requires the destination to serve
  at epoch 3 with the acknowledged keys, on the controller's route.
- `fleet_genesis_holder_is_continued` ends a first holder's process before any move and
  requires it to serve at epoch 2 under an `ORIGIN` named by the genesis holder.
- `fleet_restarted_place_is_routed_from_its_head` restarts a moved group on its platform
  host with no word reaching the controller and requires the route to name epoch 3 within one
  sweep.
- `fleet_continue_is_not_charged_a_slot` brings a host that holds two Places back offering
  one slot and requires it to serve both.
- `controller_spends_nothing_on_a_cold_place` loads 1,000 cold Places with no move and
  requires controller head fetches over 10 s to lie in 80..=100 at rate 10 and equal 0 at
  rate 0.
- `cold_place_is_loaded_when_named` proves each Place is cold with the sweep on (8..=10 reads
  over 2 s at rate 5), then requires a drain to move it with its acknowledged keys, a move
  over a head that advanced while cold to expect the fresh pair and settle one epoch later,
  and a removal to zero the node's held count for drain completion.
- `move_refused_no_head_when_controller_cut_from_bucket` cuts the controller's bucket node
  from the simulated bucket and requires a move of a bound Place to refuse `NoHead` with no
  open permit, then succeed once restored.

### Preparing a host for an App

Before an App moves to a host, that host makes the App's release ready to start and says so.
The previous holder serves throughout, and nothing of the App runs on the new host until its
move.

- **The order.** `PrepareOrder` names the Place, the target node and its incarnation, the
  digest of the release's admission record and an attempt. Attempts of a Place only grow.
  The order carries nothing else of the release: the host reads the record from the Fleet
  bucket and checks it against that digest. For an App that created Places it also names the
  digest of the newest Places record the controller keeps, and the births of the App that the
  host holds already or has a Permit for. The Fleet key signs the order ("The signed order
  names the Place", FLT-10).
- **`PrepareAsk(order, signature)`** starts the attempt and answers at once with
  `PrepareAnswer(Some(report))`. The report names the order it speaks for and its state:
  `PrepareRunning(step, count)`, `PrepareReady` or `PrepareRefused(why)`. The steps are
  fetching code, copying site files, building and checking. The count grows with every object
  stored and every step done, so a long step shows progress. `PrepareReady` promises that this
  incarnation can start the release from what it holds.
- **What the host does.** It reads the record, then builds the release through the pipeline of
  every deploy, with the approvals that the record holds, so nobody is asked again. The built
  assembly and the deployment have to equal the record's. The result is a stopped group with no
  assignment. The host refuses what it cannot give by name: another Hirsel version, the bucket
  credential, the stream listener, dedicated cores, and secrets or sources that the release
  reads. A source outside the host's sealed values (`env:`, `file:`, `dotenv:`) belongs to the
  App's home host, so such a release is refused with `SourcesMissing`. When the host cannot open
  one of the sealed values, `SecretsMissing` lists every sealed name that the release reads.
- **Another Hirsel version.** A record counts only for hosts of the Hirsel version that admitted
  the release. Another version may read other rights out of the same recipe, and only the host
  that has the release installed can compare the two and leave the approval as it was. After an
  upgrade that host therefore admits its installed releases again by itself, one App at a time.
  It starts when it has reconciled with its launcher. It reads the App's record, builds the App
  with the approvals the record holds, and uploads a new record with the next serial and its own
  version. It leaves the Place templates of the record as they are, because a host that takes the
  App over builds its own. Only then does the App name the new record. Its activation, assembly
  and process stay as they are. Until the new record is there, no other host of the new version
  can take the App over, and deploying the same source is not unchanged: it admits the release
  and writes a record. The host that takes over runs its own build of the release under the same
  activation, so a call is checked against the image that runs, not the one in the Store's row.
- **When the release cannot be renewed.** The App keeps its old record and goes on serving. A
  deploy, a move or the removal of the App ends the work, and the host does not wait for it.
  After a failure that can pass, such as a full launcher or an unreachable bucket, the host
  tries again 60 seconds after it has looked at its last App. Three reasons last, and the App's
  row keeps them beside the record: the new compiler refuses the release (`CompilerRefused`),
  the new version reads other rights out of the recipe (`OtherRights`), or the release has
  another identity (`OtherIdentity`). The host then tries again when it starts, and a deploy of
  the App writes a record of the new version.
- **An App that was here before.** A stopped group of an earlier stay is replaced with the
  record's settings and release. Its old assignment ends in the same transaction, and only a
  move of a later generation seats the App again. A group that runs is refused with `RunsHere`.
- **An earlier copy that still ends.** After a move the order also names the generation of the
  seat that serves the Place. A host whose own seat is older holds a copy whose Store takes no
  more commits, but the copy may run until it finds that out. The host leaves it alone and
  answers `PrepareAnswer(None)`. It answers the same while an earlier group of that name is being
  removed or saved, and while a birth that the order does not keep still ends. The controller
  stores no refusal, sends the order again as usual, and the host prepares the release once the
  copy has ended.
- **An update whose end the host has not heard.** An App's own Catalog orders its update at the
  host that runs the App. Until that Catalog has heard how the update ended, it answers a Prepare
  of the updated release with `PrepareRefused(UpdateUnsettled)` and prepares nothing. This is the
  only refusal that keeps the Prepare open: the controller stores none, the Place's status names
  the wait, and the host goes on with the same attempt once it has recorded the end. The time limit
  below starts again with each such answer. A release that the Catalog never ordered is refused for
  good.
- **Repeats.** The host answers a repeated order with that attempt's present state. An order
  with a higher attempt replaces the one before it. An order whose attempt is below the highest
  one this incarnation has seen for the Place, in a `PrepareAsk` or a `DropPreparedAsk`, changes
  nothing, and neither does a Prepare whose attempt was dropped. The answer then names the
  attempt the host has, or is `PrepareAnswer(None)`.
- **`PrepareStatusAsk(place)`** changes nothing and answers the same report, or
  `PrepareAnswer(None)` when the host has prepared nothing for the Place.
- **`DropPreparedAsk(order, signature)`** ends every attempt of the Place up to the order's
  and deletes the stopped group and its local copy. It never touches a group that holds or has
  held the Place under a move of this incarnation, and never deletes a bucket object.
  `PrepareAnswer(None)` says that nothing of those attempts is left. A repeat answers the same.
- **No drop.** A host deletes a prepared group by itself 24 hours after the last order or
  status question for its Place. A restart of the host begins those 24 hours again. The same
  attempt may then be ordered once more.
- **Restarts.** A host that restarts keeps a finished release and deletes a half-prepared one.
  Its incarnation is new, so the controller signs a new order. The host reads the record and
  checks itself again, and builds nothing when it holds that record's release. When only the
  launcher session ends, the host starts the attempt again by itself, at most three times.
- **Refused orders.** A wrong signature, another node and, except for an upgrade, an incarnation
  that is not the host's own are answered with `ErrorAnswer(DeniedClass, words)`. The host changes nothing.
- **Words.** Each text in a `PrepareWhy` is at most 512 bytes. It names what is missing and
  holds no secret value.
- **The release row.** The controller keeps one row per Place in its Store: the current and
  the previous release (record digest and activation), the highest attempt and the open
  Prepare. The open Prepare always names the current release: recording a new release starts
  a new attempt on the same host. The row goes in the transaction that removes the Place.
- **An App with Places.** A move to another host needs the App's recorded namespace. The
  target checks the Places record against the signed digest and the App name. Before changing
  its Catalog it refuses a class with template site files by name, including a closed class
  with live births. It imports the namespace, configurations and selected templates, keeps
  the births named by the order and refuses to discard a running birth. Before answering
  `PrepareReady` it builds each template from its recorded recipe under the recorded ceiling
  and stores its own assembly and Describe in the imported rows, so the record may come from a
  host of another Hirsel version. A template it has built before stays as it is while births
  that remain on the host may run it. It refuses another recipe, and a template that reads
  rights above the ceiling, by the name of the class. A first placement can create a new
  namespace.
- **Places that follow later.** The App's created Places may reach its host after an update that
  drops their class is approved there. The host keeps the dropped class, closed, until it holds
  no Place of it and the controller lists none, so a late Place is taken in like the others.
  A class that the update keeps cannot change its Room or origin in that time either: the
  deploy is refused with that reason until its Places have arrived or the controller lists
  none.
- **Planned moves.** Once the target is ready the controller asks the holder to settle the
  App's Places for that attempt. The holder saves the order, lets cutovers finish and waits
  to start further changes. Calls to running Places continue. The holder uploads its last
  record and names the attempt in `KeepPlaces`. A drain waits for that answer while the
  holder is not lost. A record too
  large to keep or births behind their current template stop a planned move with
  `PlacesTooLarge` or `PlacesBehind`. A signed withdrawal lets the holder resume changes.
- **Before a Permit.** The controller checks both the newest digest and the list of births
  the target holds or has a Permit for. A change to either starts another Prepare, even when
  the release is unchanged. The earlier ready answer and settlement cannot admit that move.
  Recovery after loss of the holder, with or without a drain, uses the last record the
  controller kept and waits only for the target. Each birth starts with its recorded selection when one exists.
- **No Permit before `PrepareReady`.** For a Place with a release row, a move, a co-move of a
  unit and a recovery Permit to a host other than the holder need an open Prepare of the
  current release that this incarnation of the target answered with `PrepareReady`. Without
  it the move is refused as `NotPrepared` and nothing is written. A recovery starts the
  Prepare itself and writes its Permit once the host is ready.
- **Asking.** The controller commits the attempt before it sends the order, and sends it again
  every second until the host is ready or refuses. It asks its own host's Catalog the same way.
  The host's step and `PrepareReady` are not stored: a restarted controller sends the same
  attempt again and the host answers its present state. A new incarnation of the target gets a
  new attempt. An answer counts only when it names the open order and comes from that node and
  incarnation.
- **First placement.** A reviewed placement on a host other than the controller's writes the
  Place row and the release row and sends no Assign. Until the Prepare ends the row names a
  host that does not serve the Place. When the host is ready, one transaction writes the
  Assign and ends the Prepare. A refusal ends the Prepare and stays in the Place's status; the
  same placement request sent once more starts the next attempt. The command names the admission
  record of its release, so the placement neither waits for the host's registration nor uses the
  record of an older one. A command without a record is refused with "deploy this App once more".
- **Drains.** Before a drain looks for the Place's release it records the admission record
  that the holder's Catalog registered for the group, so a Place that never moved and one
  whose App was updated both prepare the release they serve. A hard unit moves only when
  every member is ready. The end of a node's drain drops the Prepares of the Places that node
  holds and no others.
- **Giving up.** `host.operator.admission_ms` of the controller's own host bounds the time
  without progress, never the whole Prepare. Only a higher count is progress. A controller
  restart gives the host the whole time again. When the time is up, or the host refuses, the
  Prepare ends and the reason is one of the Place's refusals ("Destination reservation and
  phased drain"); the Place stays with its holder.
  The first Places record that the controller keeps for an App ends its refusals, because no
  host could prepare the App without one.
- **Dropping.** Another target, a refusal, the time limit, a target that is no longer
  `Serving` and the removal of the Place end a Prepare without a move. The same transaction
  writes a drop row for `(Place, node)`. The controller sends `DropPrepared` for it every
  second, signed for the host's current incarnation, until the host answers that nothing is
  left, so a lost message or a controller restart leaves no copy behind. The row goes without
  that answer only when the node is revoked, holds the Place, or gets a new Prepare of the
  Place. While a Permit to the node is open the drop waits.

Laws `fleet_permit_waits_for_the_prepared_release`,
`fleet_prepare_outlives_controller_and_target_restarts`,
`fleet_prepare_starts_again_for_a_newer_list_of_created_places`,
`fleet_prepare_ends_only_without_progress`,
`fleet_prepare_moves_on_to_the_controllers_own_host`,
`fleet_retired_place_drops_its_prepared_copy`,
`fleet_co_move_waits_for_every_prepared_place`,
`fleet_first_placement_assigns_only_the_prepared_release`,
`fleet_refused_first_placement_is_prepared_again_on_the_same_request`,
`fleet_drain_waits_for_the_controllers_own_host_to_prepare`,
`fleet_drain_prepares_the_release_that_the_holder_registered`,
`fleet_drain_goes_on_once_the_other_host_heard_the_updates_end` and
`fleet_drain_moves_a_hard_unit_only_when_every_member_is_prepared`.

### Updating an App on another host

An operator deploys and rolls back an App on the controller's own host, wherever the App runs.
That host builds and approves the release, and the App's holder installs it with the ordinary
deploy. A release of an App that this host serves asks nobody.

Only the first host has the controller's socket. The Catalog of any other host keeps its question
until the host's link fetches it with `HolderNeedAsk` and sends it to the controller as
`HolderAsk`. The controller answers `HolderTold`, which the link hands over as `HolderToldAsk`. A
question that got no answer in five seconds counts as unanswered, and the Catalog asks again. The
controller takes such a question only about a Place that it names, and orders a release or a
retirement only for the host that runs the App.

- **Who holds the App.** When the release is built, the Catalog sends the controller
  `UpgradePlaceAsk` with the App's group and no record. `UpgradeHere` and `UpgradeUnplaced`
  continue the deploy on this host. For `UpgradeElsewhere(place, node)` the Catalog writes the
  release's admission record to the bucket, saves the request as waiting for that Place, and
  asks again with the record's digest. That second question orders the upgrade.
- **The order.** The controller commits the upgrade in the Place's release row and sends the
  holder a `PrepareOrder` with `upgrade` set. The holder reads the record and builds the release
  as for any Prepare, then cuts over from the release that it serves, under its own claim. There
  is no Permit. The Store, its data and the approvals stay. The report ends with
  `PrepareServing(activation)` or `PrepareRefused(why)`, and `PrepareReady` is never sent.
- **The installation's approval.** The Catalog that saved an installation is its only owner. The
  admission record of an installed App also carries the App's own part of the approved plan:
  tenant, name, member, revision and permissions. The holder saves it in the transaction that
  begins the release, beside the one of the release that still serves, and deletes it with the
  App. `hirsel call --instance`, `mcp --instance` and `status` at the holder answer from the
  serving release's approval, and nothing there can change it. An update that withdraws a
  permission makes a new release and record even when the program is the same, and the holder
  refuses the permission once that release serves. A host that owns or holds an App which another
  host serves names that host in its refusal. It does not forward the call.
- **Asking.** The Catalog asks the controller, and the controller asks the holder, once a second
  until the upgrade ends. The controller keeps the last upgrade and its outcome, so a question
  that names the same record never starts it twice. A host that already serves the record answers
  `PrepareServing` and builds nothing.
- **The end.** On `UpgradeServing` the Catalog records the release as installed at the holder's
  activation, in the transaction that ends the request. On `UpgradeRefused` the request fails
  with the holder's reason, and the holder still serves the release before it. A later answer
  changes nothing.
- **Restarts.** A restarted Catalog or controller asks again about the same record. The same
  command sent again joins the running upgrade. When the holder restarts, the controller repeats
  the order of the holder's earlier process. Such an order starts nothing: the holder answers
  `PrepareServing` when it had cut over, and otherwise `PrepareRefused(Interrupted)`. At the
  Catalog's next question the controller orders the same record again from the holder's new
  process, under a higher attempt. The request keeps its ID and its approvals, and nobody repeats
  the command. The third attempt that ends before the cutover fails the upgrade with the
  holder's reason. So does a holder that is not reachable at that question. The App then takes
  another deploy.
- **The first deploy.** A deploy that places the App on another host waits the same way for the
  record that it was placed with. The controller answers `UpgradeRunning` until the App has its
  Place and has opened its Store, and then asks the holder once. A failed first start ends the
  deploy with the holder's reason, as it does on this host.
- **Moves.** While the holder answers, a move, a co-move and a Prepare of the App are refused
  as `UpgradeOpen`. An upgrade is refused while another host prepares to take the App.
- **Loss of the holder.** Before ordering a change of release the controller saves the Store's
  current activation in the signed order. Only that upgrade can commit the next activation.
  When the holder is suspect or stops answering during a drain, the controller reads the same
  Store again. An unchanged activation selects the earlier record. A higher activation selects
  the ordered record, even if both releases use the same code. Recovery waits if the controller
  cannot verify the head or it precedes the saved activation.
- **Racing the cutover.** The controller prepares the selected record on another eligible host
  and pins its launch to that activation. The Runner checks it before claiming the Store with
  the move Permit. If the cutover wins first, the old launch cannot claim the Store. The
  controller prepares the committed release and the target can use the unspent Permit again.
  If the move wins first, the former holder loses its claim. The ordinary move carries over
  the acknowledged writes in either case.
- **The waiting request.** Once the new holder has claimed the Store, the controller answers
  `UpgradeServing(node, activation)` for a committed change or `UpgradeRefused` naming the host
  lost before cutover. A late report from the former holder cannot change that result.
- **Operator choices.** When the holder's release needs an operator, for example for a migration that
  drops a table, the holder's request is held and its report is `PrepareHeld(preview)`. The
  controller ends that upgrade as undecided and answers `UpgradeHeld(node, preview)`. The Catalog
  then holds its own request and shows that preview. An approval builds a new record that carries
  the decision (`decided`), and that record is ordered like any other. The holder applies the
  decision only to the migration that it names and otherwise asks again. A preview over 256 KiB
  is refused.
- **Status.** Each host tells the controller the state of the Apps it holds, in the datagrams
  that also carry its web names: activation, health and why an App does not run. The controller
  tells the Apps of other hosts to its own host's Catalog when something changed, and every ten
  seconds (`HeldAppsAsk`). It uses only what the App's current holder said in its current
  incarnation. An App whose holder does not answer has the health Unknown, with that reason.
  `hirsel status --group NAME` shows this state and the host. On Linux, both
  this command and `hirsel status` report when the selected host runs without
  [cgroup limits](../launch-settings.md#host-require-cgroups).
- **Several members.** Each member of a revision settles alone with the result that the App's host
  gives it: a refused member does not change the others. A member that waits for another goes on
  when that one serves the selected activation or is parked at it, and otherwise says which host it
  waits for and why.
- **Retiring.** An operator retires an App with `hirsel host retire` on the first host or on the
  host that runs the App. An installed App is retired the same way, unless its installation has an
  open update of it. The Catalog asks the controller to retire a Fleet App even when the App runs
  on the controller's own host. It sets `retire` and names the request digest as the record. The
  controller orders the holder, which stops the App and removes it as its own operator would,
  and answers `PrepareRetired` once the App is gone. The controller then ends the Place but keeps
  its Store (`StateKept`), so that no drain or move starts the App again, and answers
  `UpgradeRetired(node)`. Only then does the Catalog drop any remaining copy here. A
  holder that restarted before the order removes nothing, and the controller orders it again.
  If the holder is lost during retirement, the same request follows the App to its new holder.
  A refusal ends the request and leaves the App. Until
  `hirsel fleet remove --place P` erases the kept Store, a deploy under the App's name is refused
  with that command.

Laws `fleet_upgrade_ends_once_with_what_the_holder_reports`,
`fleet_lost_holder_before_cutover`, `fleet_lost_holder_during_cutover`,
`fleet_lost_holder_after_cutover`, `fleet_lost_holder_during_retirement`,
`lost_holder_recovery_pins_the_launch_to_the_committed_activation`,
`lost_holder_recovery_reuses_an_unclaimed_permit_after_a_late_cut`,
`lost_holder_recovery_returns_a_committed_release_to_its_catalog`,
`a_holder_installs_an_ordered_release_over_its_app`,
`the_catalog_answers_for_an_app_as_the_host_that_runs_it`,
`the_controller_tells_the_state_of_an_app_only_from_the_host_that_runs_it`,
`a_holder_waits_for_the_decision_that_its_release_needs`,
`a_deploy_of_an_app_on_another_host_ends_once_with_its_answer`,
`a_first_deploy_to_another_host_ends_once_with_its_answer`,
`fleet_retired_app_keeps_its_store_and_is_not_placed_again`,
`fleet_retirement_here_survives_a_later_drain`, `a_retirement_here_waits_for_the_controller`,
`a_holder_retires_its_app_once`, `a_retirement_waits_for_the_host_that_runs_the_app`,
`an_operator_retires_an_installed_app`, `a_joined_host_reaches_the_controller_over_its_link` and
`fleet_app_retired_on_its_own_host_survives_a_drain`.

### The three stale-open races

Together, `ClaimAuth`, `ORIGIN` and `Deposed` close all three stale-open races and the lost-`H`
window:

1. **Delayed `A -> B` move after `C` wins.** `B`'s delayed command names `expect = (e, h_A)`
   while the head is `(e + 1, h_C)`; Store returns `Superseded((e + 1, h_C), origin, progress)` before
   any write, and `origin` names `C`'s claim, so `B` parks.
2. **Deposed local retry duel.** `A`'s local supervisor retries with `expect = (e, h_A)` after
   `B` won `(e + 1, h_B)`; Store refuses `Superseded`, the head's `ORIGIN` names no claim of
   `A`'s, and `Deposed` parks `A`'s assignment.
3. **Attached-stream janitor claiming back a moved Place.** `A`'s janitor ask carries the
   StoreId and the pair `(e, h_A)` its service observed, and opens with
   `Continue(expect = (e, h_A))` under the attempt on `A`'s row for that pair; if `H` already installed `(e + 1, h_B)`, the janitor fails
   `Superseded` before writing any `Held` row or head replace. An ask whose cause is already
   gone ends `JanitorCleaned` with zero writes.
4. **Lost `H` reply before `CLAIM`.** `H` already wrote `ORIGIN{permit_attempt = X.attempt}`.
   One `settle_permit` settles `X` as `HeadWon(e + 1)` even if `B` crashed before `CLAIM` or
   made local `Continue` claims afterwards.

## FLT-3: Control Place (`fleet@1`) and controller takeover

`fleet@1` is an ordinary standalone durable `Place` on `objects@1`.

- **Persisted state (durable in `fleet@1`):** fleet identity, node enrollments, incarnations
  and revocations, root-signed deploy keysets, operator-signed deploy approvals, desired
  workloads and the Place rows (a cold Place is these rows and nothing else, FLT-2 "Cold and
  hot Places"), rollout wave state, drain intent and disruption limits,
  and one write-ahead permit row per outstanding Place move.
  A host mints its own incarnation: each open of its catalog commits one more (RUNNER-SPEC
  §14.12.1), and fleet@1 records the value the host reports under the `NodeId` it enrolled.
  The node running the controller has two: its roster row counts the controller's starts, and
  its host's own incarnation is the one its Places and route grants name. Every other node has
  one, the same in both. A host that lost its disk opens at incarnation 1
  with no enrollment, and fleet@1 enrolls it under a fresh `NodeId`, so `(node, incarnation)`
  never repeats.
- **Saved state stays readable.** A release opens the controller Store, the platform Catalog,
  the host session Store and the local bucket index as any earlier release saved them.
  `core/programs/fleet/saved_controller_rows.hirsel`, `core/programs/fleet/saved_catalog_rows.hirsel`
  and `core/programs/fleet/saved_host_rows.hirsel` record, for each of these Stores, every collection
  and stored type that main has saved. The laws in `saved_state_laws.hirsel` open each recorded
  state with the current declarations. A collection that is no longer declared needs
  `store.former`, `store.former_table` or `store.former_empty`; one with a new name needs
  `store.renamed`; a value type that SEM-10 cannot read needs `store.evolve` from a kept type
  whose `was` names the stored path (STORE-SPEC §1.2). A new collection or stored type is
  recorded by adding the lines the law prints to the end of its list. Recorded lines are never
  changed or removed.
- **Derived state (volatile RAM, zero bucket commits):** heartbeats, capacity scores, route hints,
  load rankings, the hot set, per-node Place counts and the sweep cursor (`fleet@1` never holds Archetype C compute placement; see [compute.md](compute.md)).
- **Controller takeover rule:** Only members of the restricted standby roster hold write
  credentials for `fleet@1`'s prefix. A standby candidate observes the current `(epoch, holder)`
  and bucket-committed progress (any control transaction counts as progress; an idle controller
  commits an explicit beat). Only after observing unchanged progress for a full healthy window
  (plus jitter) does a candidate attempt takeover, conditioning its head CAS on **both** the
  probed `(epoch, holder)` **and** unchanged progress. A resumed beat resets suspicion and
  prevents ordinary catch-up from deposing a recovered leader. The standby reads `HeadView.claim`
  and `HeadView.progress` together with `store.head_view` and passes both as expectations
  in `store.ClaimAuth` (STORE-SPEC §12.3). Whole-Place move envelopes leave
  `expect_progress` unset.

An external Fleet starts on its bucket. Before starting the founder, set
[`fleet.bucket.*`](../operator-settings.md#fleet-bucket-endpoint) and install the
`fleet_control_write` and `fleet_bucket` credentials in the host's sealed vault.
Give the controller its own S3 principal for `PREFIX/control/*`. The worker reads, writes,
deletes and lists objects under `PREFIX/place/*`, and reads and creates objects under
`PREFIX/code/*` and `PREFIX/packs/<fleet_tag>/*` (FLT-6). On `PREFIX/cuts/<fleet_tag>/*`
its sole permission is `s3:GetObject`. The journal helper uses it to read staged objects
for a cut plan. The worker has no Put, Delete or List permission under this prefix.
The controller process holds both credentials. Everything it does under `PREFIX/place/*`
uses the worker's: head reads, erase reads, the tombstone sweep, and the source reads of cut
staging and pack GC, along with their reads of a Place's pinned pool. The controller's own
credential has no permission under `PREFIX/place/*`.
The controller's pack-pool GC also needs `PREFIX/packs/<fleet_tag>/*` and
`PREFIX/cuts/<fleet_tag>/*` for listing, deleting and aborting uploads, and its cut stager
reads and creates objects under `PREFIX/cuts/<fleet_tag>/*`: it copies a pinned cut there byte
for byte. It is the only principal that lists or aborts pool uploads. Each
round, it marks what every pinned Place's head reaches inside that Place's pinned pool, and
what every `Pinned` cut's staged copy reaches inside its tenant's pool. It deletes an
unrooted pack, pending upload or rowless cut generation only after two sightings at least
the configured grace interval apart, and limits the combined DELETEs and aborts per round.
[`host.fleet.pack_gc`](../launch-settings.md#host-fleet-pack-gc) sets these bounds and the
staging deadline, cut quota, round period, list rate and worker budget. Defaults are 900,000 ms,
32 operations, 60,000 ms, 1 GiB, 60,000 ms, 10 lists per second and 8 MiB respectively. An expired
or abandoned cut loses its row first and is then deleted as a rowless generation, under the same
grace and budget. A head it cannot read freezes that Place's pool and no other. A round that a
refused request or a missing credential stops or cuts short is reported as a bucket failure.
The launcher persists a fresh control prefix in `STATE/store` before the first open
and pins the StoreId before opening operator sockets. Every later controller open uses
that StoreId and disables creation.
For `hirsel up --fleet-listen`, set the four public `HIRSEL_FLEET_BUCKET_*` coordinate
variables in the system manager's environment with `systemctl set-environment` before
the first start. The generated controller and host units pass only those four variables
through via `PassEnvironment=` (other controller `HIRSEL_FLEET_*` settings require a
systemd drop-in or explicit unit environment).
Only the founding start needs them: it writes the coordinates to `STATE/store` before any
bucket request, and every later start, including after a reboot that clears the manager
environment, reads them from there. A start whose variables name other coordinates is
refused and leaves `STATE/store` as it was. A founding start without the endpoint, region
or name exits `75`, names the missing variables and writes nothing.
Use an HTTP or HTTPS endpoint with a host, optional port and optional base path. Loopback,
single-label names and bracketed IPv6 addresses work. User information, queries and fragments
are invalid in this field. The encoded base path can occupy up to 4096 bytes.
For a bucket named `backups`, use `http://s3:9000/storage` to send requests under
`/storage/backups/` or `http://backups.s3:9000/storage` to send them under `/storage/`.
Fleet preserves that choice in its saved coordinates and signs the host and path it sends.
IP literals use path addressing. Automatic credential renewal requires HTTPS.
The built-in local bucket uses `sim+http://` to require its proof on every HTTP response.
Ordinary HTTP works on the same address without requesting simulator proof.
`STATE/store` holds public coordinates only;
`fleet_bucket` and `fleet_control_write` stay in the sealed vault.

Provision a restricted standby outside the Catalog with the same controller TLS identity,
Fleet signing key, routable listen address and public `STATE/store` descriptor. Initialize
its vault and install the worker and control-prefix credentials under the same sealed names.
Run `hirsel fleet control --state DIR --listen IP:PORT` there. It observes before binding
the endpoint or opening an operator socket. The recovered controller uses the persisted
roster and commits its new incarnation before serving. Only the founding host service
can request local founder placement, which also verifies its Catalog attestation.

## FLT-4: Scoped takeover barrier, membership, routing and drain

- **Scoped takeover barrier.** Immediately after controller takeover, unknown or unreported
  holders start as `Unknown`, never as orphaned. A new controller recovers pending permit rows
  first, matches fresh head witnesses to committed permits, and probes affected incumbents
  directly (and through two independent healthy witnesses where available) for a full
  healthy-observer window (default `6 s` with `1 s` jittered beats) measured inside the new
  controller's own incarnation. The barrier is scoped **per affected Place or incumbent node**:
  one slow or silent host never stalls unrelated Places or healthy hosts.
- **Membership and correlated-disruption breaker.** The active controller observes its
  suspend-inclusive clock every second. A gap over two seconds trips the breaker, including
  a gap discovered at admission. Six-second windows begin at controller startup. Each labelled,
  serving or draining node contributes once to its domain. Direct silence after a previous
  authenticated observation requires two independent timeouts from fresh enrolled witnesses
  in distinct domains outside that domain. The controller-to-witness and witness-to-target
  paths must have known, disjoint failure dependencies across the entire probe, including
  reroutes and excluding only the target itself. Shared or unknown transit gives unknown
  evidence. Each witness probes the current target incarnation on a pinned link.
  Replies name both incarnations, the controller epoch and window. A fresh positive observation
  cancels suspicion. A missing reply or a never-heard member counts as unknown.
  A strict majority of suspects in a domain of at least two members freezes new discretionary
  moves, including operator moves and drain permits. The durable latch survives takeover.
  Initial assignment, issued permits, recovery, removal and settlement proceed. Two consecutive
  complete windows with positive evidence throughout every participating domain clear the latch.
  A roster change restarts the streak. With only singleton or unlabelled members, two on-time
  windows suffice. Status reports the latch, reason, domain counts, healthy windows and epoch.
- **Destination reservation and phased drain.** Destinations independently enforce
  `(incarnation, generation, capacity)` reservations and cordon checks before consuming a
  permit. On a host, reservations hold place slots in the host's own capacity ledger, one row
  per Place replaced by a higher generation, and end at the Place's assignment or at the end
  of the incarnation that made them (RUNNER-SPEC §14.12.3). Drain proceeds in phases (close admission, warm/transfer, collect settled receipts)
  against declared disruption budgets. A drain needs nothing from the node it drains:
  a Place leaves a silent enrolled holder as soon as a destination wins its head. An App with
  Places leaves it once the holder is lost, because until then the holder may still settle.
- **Loss of a host.** An enrolled host is lost once the controller has heard nothing from it
  for [`host.fleet.host_lost_ms`](../launch-settings.md#host-fleet-host-lost-ms), 6 seconds by
  default. Only silence that this controller process listened to counts: the time starts again
  when the process starts and after a gap of more than two seconds in its own work. The
  controller's own host is lost when its Catalog has not answered for that long. The Places of
  a lost host move without an operator, along the path of a drain: the same choice of
  destination, the same Prepare and the same Permit, each App together with its created Places.
  This is recovery, so the correlated-disruption breaker does not stop it. The host stays
  `Serving` in the roster and is no destination while it is silent. A holder that is heard again
  before a Permit is written keeps its Places, and the Prepare ends. After a Permit the head
  decides: a holder that continued its claim first keeps the Place, and otherwise it is refused
  as `NotHolder` when it returns. A created Place whose old holder won that race follows its App
  in another move, unless the App's host refused it.
- **Destination choice.** Each host's Place worker reports to the controller the place
  slots it offers and a count of its durable commits in this incarnation. The report is
  volatile and bound to the link-pinned `(node, incarnation)`. A node is a destination only
  while it is `Serving`, healthy, connected, and its current incarnation's report is
  younger than one healthy-observer window. The controller's own host has no link to itself.
  It is a destination for placement, moves, drains and recovery while it is `Serving` and its
  catalog is enrolled; its slots and allowances come from that catalog, and its incarnation is
  the catalog's. A move onto it is sent over the catalog's operator socket. The controller charges one slot of a node for
  each Place it holds and each open permit that targets it, and issues no permit to a node with no free slot (`TargetFull`).
  It keeps these charges per node in memory, with the node's held Places and its incoming
  permits: built from its committed rows when it starts, and moved from a Place's old row to
  its new one in the step that commits the row, so a later Placement in the same turn sees
  the earlier one, and a commit that fails moves nothing. The slots already charged to a node
  are the controller's per-node count (FLT-2 "Cold and hot Places"), not a walk of the Place
  rows. A removed Place charges nothing. Slots bound
  permits only: a host continuing a head that names it is charged nothing more (FLT-2
  "Takeover recovery"). A drain, and an
  operator Placement that names no single node, picks among the eligible nodes with a free
  slot using the score below. A node's score is the
  larger of its held Places over `fleet.place.host_max` and its wanted bytes over its Store
  memory budget, both read from its current incarnation's report. A node whose report names
  no budget scores on its count alone. Scores use parts per million. At or above
  `fleet.place.score_max_ppm`, the node is ineligible. Below `fleet.place.score_prefer_ppm`,
  Fleet prefers a node that already holds the same named pool. A Process has no neighbours.
  Drain, recovery and explicit moves break ties within each preference by the lowest
  score and then the lowest node id. The catalog stamps
  the effective Room on the Placement or signed want. Fleet persists it on the Place row
  across moves and reconstructs per-node pool membership with the slot counts. A Place
  with no destination stays on the draining node and the drain stays incomplete.
  A drain does not choose a host whose current incarnation has refused the Place. The refusal
  counts until the Place changes holder, that host restarts, or the operator drains the node
  again or ends its drain. While the holder is lost it counts for at most one minute, because
  nobody may be there to try again. A Place keeps its latest refusals up to
  [`host.fleet.move_refusals`](../launch-settings.md#host-fleet-move-refusals), 8 by default. The reason of a refused move
  is cut to 120 bytes and the reason of a refused Prepare to 512.
- **New durable placement.** Intersect mandatory sites and approved targets with the
  existing admission, hard affinity, slot, dedicated core, network and Store requirements.
  A volatile observation can exclude an option but cannot grant a right. Keep explicit
  targets and hard anchors authoritative. Among eligible destinations preserve soft anchor
  preference, then pool preference. Compare completion cost within the winning tier, then
  load score, then node id. If any member of that tier lacks comparable evidence, compare
  the entire tier on load score and node id alone. An incomplete lower tier has no effect.
  The controller consumes a volatile input for one exact Placement. The durable receipt
  takes precedence on retry, including when a reply was lost and costs have reversed.
  Reconciliation never recommends a move. A local preview and a live evaluation on the
  same input page report the same result, including basis, target incarnation or refusal.
  The trace records the request alias, Place, policy and snapshot revisions, window end,
  observation time and sorted eligible candidates. A replay refers to the original verdict
  without collecting another page. Preview cannot issue a grant or write to the Store.
  - **Reviewed input.** [The placement projection](../../core/programs/fleet/reviewed_placement.hirsel)
    takes a verified intent and an observation page for the same Catalog child, exact
    Placement command, full review and policy digests, snapshot and policy revisions.
    The issuing Catalog and its 16-byte request identify the child. Compare the entire
    command separately, including its own request and Place. Trace aliases must be
    one-to-one within the trace. They cannot establish equality or confer approval.
    A mismatch refuses the projection. Never fall back to an unconstrained command.
    Only reviewed node and incarnation pairs allowed by the command can contribute
    sites. Preserve local denials, require each mandatory domain and its surviving
    slot floor, and take all removal scenarios and the optional host-loss scenario
    from the review. Measurements, reservations and current tenures stay outside
    the receipt. The projection neither verifies Catalog admission nor submits a command.
    The controller looks up the receipt before projecting a supplied review and
    observation page. A foreign binding or command on an uncommitted request returns
    `InvalidRequest` without creating a receipt or issuing an assignment. A retry of
    an exact committed command returns the saved verdict without projecting the page.
  - **Domain capacity.** When required by the reviewed policy, each mandatory site must
    have eligible residual capacity in its roster failure domain. Check the surviving slot
    floor after loss of any one domain by subtracting the largest domain from the total.
    Count free slots after reservations, eligibility, scoring limits and Store checks.
    Never infer a domain from a host id or grant a location preference from these checks.
  - **Slot accounting.** The controller charges one slot per node and Place. Several
    incoming permits for that pair share one reservation. An unseated fork is reserved.
    Incumbents and seated forks occupy a spent slot until release. Trace each transition
    with its Place, node, cause and unit count. Rebuild occupied and reserved counts on
    reopen and reconcile against independently supplied funding. An uncertain slot stays
    stranded. A witness alone cannot establish funding after restart.
  - **Completion cost v1.** Compare the same complete 30-second demand window on the
    controller boot clock, less than one window old. Use the same policy and snapshot
    revisions, Place and caller class counts, and each target's current incarnation.
    Sum the estimated nanoseconds for each serial leg and wait for the slowest parallel
    branch at each barrier. Include setup, RTT per exchange, bytes divided by useful
    bytes per second rounded up, queue unless already measured, service, Front and Store
    operations on the actual path. Weight each class by its observed request count.
    Saturate sums and products. Missing, stale, incomplete and saturated costs are unknown.
    A supplied window must already be projected onto the controller boot clock.
    Missing caller counts, a missing clock projection and missing timing are distinct
    unavailable inputs. None provides a price. Never infer clock alignment from arrival
    time or assume zero work from an absent report.
  - **Existing assignments.** Advice requires three consecutive complete 30-second
    windows with positive net benefit in each. Each window must save more than one third
    of the transfer, setup, expected interruption and transient duplication cost.
    Charge that cost once over the 90-second horizon. Prefer permitted, fresh readers
    and eligible stateless work to moving a writer. Compare the entire closed hard
    affinity unit, including its resources, Front and Store paths. Advice issues no
    permit and does not change any route, grant or writer. Explicit move, drain and
    recovery retain their own admission and fencing.
  - **Failure requirements.** Bind Store reachability to the current Store, Place,
    head epoch, holder and verified connection to that holder. A delayed loss for an
    older connection cannot invalidate its replacement. Check each required removal
    separately for current sessions, fresh bootstrap, control renewal, reads, writes,
    placement and publication. Dependency identities distinguish host domain, shared
    access path, overlay, contact, relay, Front, controller, Store route and storage
    domain. A bootstrap contact need not carry an active session. Charge simultaneous
    requirements against each surviving reservation together. Host-loss tolerance
    requires a second feasible destination independent of the lost domain. Refuse an
    arrangement with insufficient capacity, unknown dependencies on a required leg or
    an unmet goal.
- **Co-location affinity.** A Place may declare a deployment co-location edge (`PlaceAffinity`)
  to an approved anchor Place (`anchor > 0`, `anchor != place`) with one of three strengths:
  `PreferSameHost` (best effort), `RequireSameHost` (hard same-host co-location), or
  `RequireSamePackHost` (hard same-PackHost co-location). A `ScopedPool` fixes a birth's
  executor partition and does not itself promise same-host residency across Fleet; a `Process`
  seat always runs in its own OS process.
  - *Compatibility and seat checks.* `RequireSamePackHost` is impossible when either endpoint
    runs as a `Process` seat or when the two endpoints have distinct resolved
    `runner.ResolvedRoom` values (`PoolId`). Fleet refuses impossible edges at initial
    placement (`AffinityIncompatible`), registered Place's `PlaceWant` (`AffinityRefused`), and move,
    before writing any Place row or permit. A hard edge naming an unknown, self, or removed
    anchor is likewise refused `AffinityIncompatible`.
  - *Hard-edge placement and move veto.* Fleet persists `affinity` on the Place row and keeps
    bidirectional hard-edge indexes across both hot and cold Places. Initial placement with a
    hard edge constrains the target to the anchor's current host and refuses if that host is
    excluded (`AffinitySplit`) or unavailable (`TargetNotServing`, `TargetUnhealthy`,
    `TargetFull`). Normal single-Place `FleetMove` (`request_move`, operator `Placement` with
    `move_existing: true`) and any partial unit move that would split a `RequireSameHost` or
    `RequireSamePackHost` pair (moving either the dependent or the anchor away from its live
    partner, including cold dependents) are vetoed **before cut** with `AffinitySplit`, writing
    no permit and sending no claim. Moving a closed hard-affinity unit together (`MoveUnit` /
    `request_co_move`, or a unit-preserving drain start) commits permits for every member in
    one atomic controller Store transaction only when the destination has capacity for the
    entire unit. When the host has too few free slots the refusal names how many are missing
    (`SlotsShort(n)`), any other shortfall is `TargetFull`, and a drain leaves the unit
    whole on its host. Moving a separated Place onto its anchor's current host
    preserves co-location and succeeds.
  - *Members of an App.* An App lives on one host and moves whole. Its live members are one hard
    unit without any declared edge. The Catalog stamps the App into each member's `Placement` and
    names it again in each registration. A first placement of a member goes to the host of its
    siblings. A command that allows only other hosts is refused as `AppElsewhere(app, node)`, and
    the Catalog refuses a review for another host before it saves it. `hirsel deploy --node N`
    refuses another host than the App's before it saves the revision. Each refusal names the App,
    its host and the command that moves the whole App. A new member that does not fit on the App's
    host is refused for that reason, and the App does not move by itself. `fleet place` with
    `move_existing: true` moves all members, and a drain keeps them together.
  - *Created Places.* An App and its live created Places are one hard unit without any declared
    edge. The controller finds them by the App's Places namespace. `fleet place` with
    `move_existing: true` moves the App with all its created Places, and a move of only some of
    them is refused as `AffinitySplit`. A drain shows the App's reason for each of them. A created
    Place that its host asks for while the App moves gets no number until the App rests on the host
    that asks; the host repeats the want. A created Place that a move ended early left on another
    host is brought back to its App by the next drain or `MoveUnit`: only the members that are
    away move and need slots. A created Place whose start the controller does not hold is refused
    as `StartMissing(place)`. A created Place still waiting for its fork is never started empty:
    a repeated ensure stays open until the fork seats it.
  - *Soft preference.* `PreferSameHost` prefers the anchor's host while below
    `fleet.place.score_max_ppm` when capacity allows, degrades gracefully to the next best
    eligible host when capacity, health or drain forces separation, and never blocks failover
    or moves.
  - *Honest availability and latency.* Residency never guarantees a µs latency SLO. Unexpected
    hardware loss may make a hard edge unavailable: recovery never silently splits a hard
    unit onto separate hosts and fails closed if co-located recovery is unavailable.
  Laws `fleet_affinity_rejects_impossible_same_pack_host`,
  `fleet_move_vetoes_splitting_hard_affinity_pair_before_cut`,
  `fleet_co_move_and_drain_keep_hard_affinity_pair_colocated`,
  `fleet_keeps_every_member_of_an_app_on_one_host`,
  `a_registration_joins_a_place_to_its_app_and_releases_it`,
  `a_review_that_splits_an_app_is_refused_before_it_is_saved`,
  `fleet_moves_an_app_and_its_created_places_together_or_not_at_all`,
  `created_places_join_the_unit_of_their_own_app`,
  `fleet_brings_a_created_place_that_an_ended_move_left_behind_to_its_app`,
  `fleet_never_starts_empty_a_birth_that_waits_for_a_fork`, and
  `fleet_prefer_same_host_prefers_anchor_and_degrades_gracefully`.
- **Whole-core admission.** Each live Place row persists `CoreAllowances { dedicated: u32 }`
  (default zero). Positive demand requires `Room::Process`. Fleet refuses
  `Room::Pool` with `InvalidRequest` before assigning the Place. Each incarnation's
  `MoveReport` includes `NodeCoreCapabilities { dedicated_total: u32 }` from
  `host.cores.dedicated`.
  - `places_open` reconstructs each node's `charged_dedicated_cores` from live
    incumbents and open incoming permits. A Place counts once per distinct node.
    Each Place-row commit updates the counter before the next admission in a batch.
  - A node must satisfy `charged_dedicated_cores + demand.dedicated <= dedicated_total`.
    A pinned shortfall returns `PlacementDenied(FullClass, "CoreAllowance")`.
    Automatic placement, moves, recovery and drain skip ineligible nodes. A co-move
    must fit its aggregate incoming demand. Drain stays held until a target qualifies.
  - A changed allowance requires a cold upgrade. With unchanged demand D, the
    [launcher](launch.md#dedicated-cores) reserves D additional cores before
    staging NEW. A shortfall leaves OLD serving.
  Laws `fleet_core_allowances_require_process`, `fleet_core_allowances_batch_move_restart`,
  `fleet_core_allowances_upgrade` and `fleet_core_allowances_drain`.
- **Network allowances and capabilities.** Because [NET-1a](net.md#net-1a-socket-option-allowance-timestamp-and-info-contract)
  charges nominal buffer requests even when the kernel grants less, a Place or Place class may
  declare `NetAllowances { tcp_kernel_bytes: u64, udp_kernel_bytes: u64, busy_poll_us: u32,
  hw_timestamps: bool }` (persisted on the Fleet Place row; default all-zero/false preserves
  backwards compatibility). Each host Place worker's volatile incarnation report (`MoveReport`)
  carries `NodeNetCapabilities { tcp_kernel_bytes_total: u64, udp_kernel_bytes_total: u64,
  busy_poll_us_max: u32, hw_timestamps: bool }`.
  - *Room isolation.* Any Place declaring `busy_poll_us > 0 || hw_timestamps` forces
    `Room::Process`; Fleet refuses a packed Room (`Room::Pool`) for such a Place
    (`InvalidRequest`). Explicit `tcp_kernel_bytes > 0` without `busy_poll_us` or
    `hw_timestamps` is permitted in `Room::Process` or in `Room::Pool` when funded.
  - *Additive ledger and eligibility predicates.* The controller maintains per-node
    `charged_tcp_kernel_bytes` and `charged_udp_kernel_bytes` in memory—reconstructed from
    committed live Place rows and open permits at controller start (`places_open`) and
    updated atomically at each Place-row commit so batched Placements in the same turn see
    earlier charges. A `Serving`, healthy node with a fresh witness is eligible for `demand`
    iff:
    - `node.charged_tcp_kernel_bytes + demand.tcp_kernel_bytes <= node.net.tcp_kernel_bytes_total`
    - `node.charged_udp_kernel_bytes + demand.udp_kernel_bytes <= node.net.udp_kernel_bytes_total`
    - `demand.busy_poll_us <= node.net.busy_poll_us_max`
    - `!demand.hw_timestamps || node.net.hw_timestamps`
  - *Refusal codes, moves and drain.* Pinned placement onto an ineligible node returns
    `PlacementDenied(InvalidClass, "NetCapability")` when `busy_poll_us_max` or
    `hw_timestamps` is insufficient, or `PlacementDenied(FullClass, "NetAllowance")` on
    additive TCP/UDP byte exhaustion. Automatic placement, moves, co-moves (`MoveUnit`),
    recovery, and drain skip ineligible nodes; drain never silently degrades a Place onto a
    host lacking its declared `NetAllowances`.
  Laws `fleet_net_allowances_forces_process_and_checks_capabilities`,
  `fleet_net_allowances_additive_ledger_across_batch_moves_and_restart`, and
  `fleet_net_allowances_drain_never_degrades_onto_unqualified_node`.
- **Drain status.** The controller answers one record per node, read from its committed
  Place rows and the roster:
  - `accepted`: the roster marks the node `Draining`, so admission to it is closed.
  - `completed`: accepted, the node holds no Place, no open permit targets it, and no App
    name that the controller publishes can still lead a browser to it. Nothing else completes
    a drain.
  - The counts behind `completed`: Places held and open incoming permits.
  - One disposition per Place the node is party to: on the node, moving out or moving in
    (with the permit's attempt, target `(node, incarnation)`, generation, and the target
    incarnation's last report with the controller times it was last heard and last
    advanced).
  - `blocked`: accepted, not completed, no permit is open for a Place of the node, none of
    the Places it still holds has a host to go to, and at least one of them was refused.
    `fleet drain --wait` then exits 1 with the reasons.
  - Per Place, the refusals `(node, incarnation, reason)` and, when no move has started, why
    the controller could not start one.
  - Per Place, the open Prepare: its node, incarnation and step. While one is open the Place
    has a host to go to, so the drain is not `blocked`.
  - The controller `(node, incarnation)` that answered.
- **Ending a drain.** The operator can end a drain. The controller commits the member back
  to `Serving`, so it is a destination again, and drops the drain's refusals and waits. A
  permit already issued stays open and settles as any other; a Place without one stays on
  the node. App names follow their Places, so names of Places that stay are not changed.
  Ending the drain of a node that is not draining succeeds and changes nothing. A waiter on
  the ended drain stops with exit 1. Law
  `fleet_ended_drain_keeps_places_and_finishes_permitted_moves`.
- **Operator requests.** The controller answers these requests (`live_control.operator`):
  the record of every roster member; a drain of one node; the end of that drain; the record for a drain
  receipt; and revocation of an invited seat. A drain commits the roster's drain intent
  before it answers with the record and a receipt `(node, controller, controller incarnation)`. It says
  the drain is accepted, never that it is completed. The same drain again returns the same
  receipt. A waiter keeps the receipt and, after any interruption, asks for its record
  again. A controller answers only a receipt its own incarnation issued. Any other receipt
  is refused with the answering controller's identity, and the operator must issue the
  drain again. A drain of a node that has stopped answering is accepted and completes
  when a destination has won the head of each Place it held. Initial placement
  selects a serving host for a group of 1 to 128 bytes. A pinned host can refuse
  with `TargetNotServing`, `TargetUnhealthy` or `TargetFull`. The placement
  verdict identifies the selected node and its incarnation. After that host creates
  the Place's Store, the controller learns the head pair from its first head read.
  Law `fleet_deploy_skips_draining_host`.
- **Deploy delivery.** A deploy reaches its host as a signed order on the Fleet link the
  host dialed. The order is `(group, place, node, incarnation, generation)`, and its signature is
  the Fleet key's Ed25519 signature over the assignment bytes of RUNNER-SPEC §14.12.2,
  which the host verifies under the key it pinned at enrollment. The link and anything
  that relays the order are therefore untrusted. The controller signs once, at the deploy,
  and commits the order and signature in the `fleet.deliveries` table in the same
  transaction as the Place's row. It then sends the same bytes to the host every 50 ms
  until the host answers `Taken` or a refusal in its own words, and a restarted controller
  resends from the stored row. The controller hears an answer only from the ordered host,
  on a link at the ordered incarnation, for the ordered generation, and commits it. A
  refusal of a Place whose Store was never found also deletes the Place's row in that
  transaction, so the host's slot is free and the Place can be deployed again. Each deploy
  of a Place takes the generation after its last order. When the ordered host joins under
  a later incarnation before it answers, the controller signs the order again for that
  incarnation at the generation after both the order's and the Place kernel's desired
  one, and commits it before sending. The kernel takes the re-sign first as the event
  `OrderResigned`, which writes the kernel's incumbent incarnation and desired seat
  (node and generation) to the new order's; it refuses when a move of the Place is open
  or the kernel seats another node, and then no order is signed. A fifth request reads
  a Place's order and its answer; with no answer the order is still pending. Law
  `fleet_deploy_delivers_signed_order`.
- **Invitations.** Minting an `hj2_` token commits its public verifier and expiry.
  The unpadded base64url body encodes a little-endian u32 version 2 followed by
  the controller seed, expiry and secret seed. The launcher checks both version
  markers before host setup. Only the new invitation table can authorize a join.
  The verifier derives from SHA-256 of the length-framed domain
  `hirsel fleet invite v2` and length-framed body. Both bearer and host sign the
  length-framed join profile and length-framed binding of verifier, pin, listen
  address, Catalog and recipient. Each length is a little-endian u32.
  Redemption on the pinned QUIC protocol `hirsel-fleet-join-2` binds a host identity
  and listen address to the next roster ID. The controller signs the allocated ID,
  the host's public pin, the invitation's public seed digest and the catalog's
  Ed25519 attestation public key. The catalog verifies this receipt before it starts a Fleet link. Law
  `fleet_join_token_admits_once`.
- **The host's link endpoint.** The `fleet_link` helper
  ([FLT-10](#flt-10-a-host-runs-a-bucket-backed-place)) is a host's endpoint. The host's
  launcher runs it in the host state directory while the host is enrolled and has
  `host.fleet.listen` set. `STATE/fleet` holds the host's link identity `key.der`
  (PKCS#8 P-256) and `cert.der`, whose SPKI pin the controller enrolled. The endpoint joins
  the roster under the node number and incarnation the host started it with and asks
  the host on `STATE/fleet-link.sock`. Every second it reports 4096 bytes for each of the host's `running_places`, which it rereads with `NodeAsk` once a
  second, to the controller as the bytes the host offers for Place records, with progress 0. The endpoint
  holds no Fleet key and decides nothing: it passes each order and its signature to the
  host as `AssignAsk` (RUNNER-SPEC §14.12) and returns the host's answer. The host's
  ledger answers `Taken`. A host that is busy or whose Store failed gets no answer sent,
  so the controller's next resend asks again. Every other refusal travels back in the
  host's words. The endpoint repeats its last answer to a resent order without asking the
  host. While the host has not answered an order, a repeat of it is dropped, so repeats never
  delay the host's other questions, such as an App's request for its created Places. It
  passes each move and its signature to the host as `MoveAsk` the same way. It
  answers a move only when the host refuses it for good (FLT-2 "A refused permit"), and
  writes that refusal to the host's log. The controller settles a move from the Place's head.
  The controller and host can use separate state directories. A deploy must start
  a registered group that idled out without an operator command beside the host.
  The native law `fleet_deploy_delivers_signed_order` checks delivery and replay.
- **Operator placement.** The controlling host accepts `PlacementAsk` on its
  operator ingress. A root group the catalog
  admitted reports `awaiting_store` until an operator Placement assigns its Place. The separate Fleet link listener denies this request. The host
  forwards it to `placement.sock` below its private state directory.
  Only the controller's own host has that socket. A joined host cannot forward a seat:
  there `hirsel fleet review`, `fleet place` and `fleet drain` name the main host's address
  and exit 1. On the main host, a controller that is down exits 75.
  A new assignment is forwarded only as a reviewed seat. First the operator sends a pinned
  `ReviewPlacementAsk(Review)`. Its children, seats and origins are each strictly ordered
  and capped at 1,024, and the encoding is at most 1 MiB. The controlling catalog checks
  the review and durably records it under its 16-byte parent. It answers
  `ReviewPlacementAnswer(P0)`, where P0 is the SHA-256 of the review's canonical encoding.
  An exact replay by the same principal returns the same P0. A different map under that
  parent, or a child or seat that already belongs to another review, is a conflict.
  The catalog records a First child's immutable registration admission in the same
  transaction as that child's Store wait. This happens only when the approved request
  matches the review exactly: same begin bytes, same principal, and the same group and
  incarnation as its seat. Otherwise the transaction aborts. When the admitted group first
  opens its Store, the catalog checks the Describe, release, group and assembly against the
  admission. A mismatch aborts the open.
  A fresh root on a Fleet Bucket host that no review covers is held after assembly. The
  catalog launches a Describe helper, checks the result and holds the request at the
  `registration` stage. That stage exposes the begin bytes, the group and incarnation,
  the release pair (the identity digest of the checked Describe, and the deployment digest
  of its digest and the request's assets) and the command the catalog would stamp for the
  root. The catalog refuses to approve the stage until a review covers the request. Once a
  review covers it, the next decide runs the Store wait and records the admission.
  Before `hirsel deploy` saves a revision, it asks the controller whether each new member can
  have its Place. `CheckSeatAsk(request, group, place, node, places)` takes the route of `PlacementAsk`
  and gets the same `PlacementAnswer`, but reserves nothing. `places` counts the first Places
  that the deploy needs on the node. A Place that serves another group or was removed, a name
  whose retired Place keeps its Store, a node that is no member, a draining node and a node
  without room for `places` are final refusals: the deploy exits 1 and nothing is saved. The
  state can change after this check, so the controller
  checks each placement again.
  `hirsel deploy` then reads the hold itself. It derives the review parent from the member
  request, chooses the controller node unless `--node` names a member and derives the
  Place number from the parent unless `--place` supplies one. If it cannot build that review,
  it refuses the held registration, so that another deploy can run. Otherwise it submits the review,
  approves the registration and sends the reviewed placement. On reconnect the
  catalog reconstructs the pending placement from the saved review and group stamps
  in the deployment receipt. Replays undergo the same command and principal checks.
  A manual seat saved before an upgrade can still be submitted with
  `hirsel fleet place --request-id ID`. A missing review is reported to the operator.
  For manual placement, `hirsel fleet review --group G --registration OP --place P --node N` reads that hold,
  sends the controller the same `CheckSeatAsk` for Place P and node N, and stops at a refusal. N may be any other member, also one that
  never had the App. The command
  builds the one-child, one-seat review whose parent is a fresh request ID, saves the seat
  next to the operation receipt and sends the pinned `ReviewPlacementAsk`. The operator
  then approves the registration with `hirsel op decide` and sends the saved seat with
  `hirsel fleet place --request-id ID`.
  The new `PlacementAsk` must be pinned and come from the approving principal. It carries
  `review = Some(control, parent, P0)`, exactly the catalog's stamps and `allowed = [node]`.
  The Catalog adds the digest of the release's admission record to the command it forwards.
  The SHA-256 of its canonical encoding, taken with `review = None`, must equal the seat's
  command digest. Every child must be admitted, and a child or target of
  another Catalog is refused until admission attestations exist. Moves carry no review.
  The controller commits a verdict for the 16-byte request ID. Repeating the same
  command returns that verdict, including a refusal. Reusing the ID with different
  fields returns a conflict. A refusal that repeating cannot change (`Conflict`, `Full` or
  `Invalid`) also ends the registration that waits for this Place, with the controller's reason.
  The App can then be deployed again under a new request ID. The Placements the controller reads in one turn commit in
  order and share one durable wait: none is answered, sent to its host or listed in a
  status before that wait, and a second command for a Place of the turn waits for the
  next turn. For an assignment the same transaction stores the
  Place and signed order. For a move it stores the permit with the verdict before
  the move pump sends a signed order. Admission and delivery have distinct results.
  An eligible remote node must be serving, reachable, recently heard and have a free slot.
  The controller's own host must be serving and have a free slot.
  The optional node list restricts eligibility. A move excludes the current holder
  before ranking, and follows the fenced head protocol.
  Automatic selection follows FLT-4 "Destination choice".
- **Minting a token.** `hirsel fleet invite --state DIR [--failure-domain LABEL] [--expires-at UNIX_MS]
  [--json]` prints a single-use token: it admits one binding, and presenting that
  binding again reads back the same enrollment while its seat is live. Minting leaves the
  roster unchanged. The controller stores the optional domain under the invitation's
  bearer public key and copies it into the enrolled row when it spends that invitation.
  Domain labels match `[a-z0-9][a-z0-9._-]{0,62}`. Omitting the flag leaves the member
  unlabelled. A new enrollment is required to change domains. The JSON mint reply includes
  a public `invitation_id`. Pass that ID to `fleet revoke` to withdraw the bearer before
  redemption. A repeated withdrawal succeeds. A spent invitation retains its enrollment.
- **Revoking an invited seat.** `hirsel fleet revoke NODE --state DIR [--json]`
  commits the redeemed seat as `Revoked` while it is still `Invited`. Repeating the
  command for a revoked node succeeds without changing the roster. A serving or
  draining node and an unknown node are refused. The revoked node cannot join on the
  Fleet link, and its own token binding is refused as `Roster(Removed)` on replay.
  Law `fleet_revoke_invited_seat`.
- **Founding one host.** On a single Linux systemd host, `sudo hirsel up` (with no Fleet
  settings and no `--join`) checks that `127.0.0.1:7443` and any persisted bucket port are
  free, installs and starts `hirsel-state.service -> hirsel-fleet-bucket.service ->
  hirsel-fleet-control.service -> hirsel.service`, starts a loopback bucket under
  `STATE/bucket` with `fsync` on, and founds node 1 on it. If `STATE/sealed/host` does not
  exist yet, `up` uses `--recovery-recipient HEX` when given, or atomically writes a fresh
  32-byte X25519 private key to `/etc/hirsel/recovery.key` (`root:root`, `0400`, never
  overwriting an existing file) and prints the path with a backup warning. The bucket daemon
  generates `fleet_control_write` and `fleet_bucket` once from system random and stores them
  sealed in `STATE/sealed/values/`; it refuses cleanly without overwriting if credentials
  are missing while `STATE/bucket` already holds data (`index` or `blobs`). The controller
  stores its roster in that bucket, and the Catalog keeps `platform.db` locally. Restarting,
  rebooting, or repeating `sudo hirsel up` reuses the saved bucket, Store ID, identities,
  recovery key, and credentials. The service stores its P-256 link identity and Ed25519
  assignment key under `/var/lib/hirsel/identity`.
  `hirsel fleet status --state /var/lib/hirsel`, run as the service user, reads the
  controller's durable membership. An external-bucket or joined host never installs
  `hirsel-fleet-bucket.service`. There is no Directory-to-bucket conversion command: a new
  single-host install uses the loopback bucket, and `--fleet-listen` (or
  `HIRSEL_FLEET_BUCKET_*`) founds on a configured bucket.
- **The controller process.** `hirsel fleet control --state DIR --listen IP:PORT`
  runs the controller in the foreground (`fleet_control/main`, installed as
  `libexec/hirsel/fleet_control`). `DIR/store` is the operator's descriptor: the control
  prefix and the pinned control Store ID. The control Store in that bucket holds the roster,
  the control table, the delivery table and the controller incarnation. `DIR/identity` holds
  the link identity `key.der` (PKCS#8 P-256) and `cert.der`, and the Fleet's assignment key
  `assign.der` (PKCS#8 Ed25519) with its 32-byte public key `assign.pub`. On the
  founding start, before the control Store ID is pinned, the controller generates the link
  identity and assignment key when none of these files exists. Any later start refuses a
  missing or incomplete identity: restore it from a backup. A standby controller restores or
  copies the founder's identity files.
  Only the controller holds the assignment key, and it refuses to start unless the pair
  signs and verifies. The assignment key is not rotated, and a design that rotates it must
  keep each key that a live HORIZON record or an undesignated removal pins able to sign for
  that scope until the designation (STORE-SPEC §12.6, obligation 4). The [`fleet.bucket.*`](../operator-settings.md#fleet-bucket-endpoint)
  settings name the external bucket. The launcher passes the coordinates and the sealed
  worker credential as bucket rights, and the control writer as its `Cred` grant. The
  remaining settings are arguments. They include the listen address, DNS steering, worker
  recovery recipient and, on external controllers, the control prefix and its StoreId.
  Place P's Store is the prefix `<prefix>place/<P>/`. The controller reads its head
  through a bounded pool of retargeted clients started on first need (FLT-2).
  `DIR/fleet.sock` is the operator socket, open to the
  owner's UID. A start removes a `fleet.sock` or `placement.sock` on which nobody
  answers. While a controller answers on one, a second start exits 75 before it opens
  the control Store. Each start commits the next controller incarnation before it opens a link,
  so a receipt from an earlier process is stale. A first start enrolls controller node 1 under the
  identity's pin and `--listen`. A later start with another key refuses. The process
  admits invited nodes, drives the links, runs the moves a drain needs, and answers one
  operator request per connection, as one length-prefixed request frame and one answer
  frame. `hirsel fleet status --state DIR [--json]` prints the bucket coordinates the
  controller runs with (`bucket`) and the record of every roster
  member, with, per reason, the member's Places that stayed awake past their idle
  deadline (`awake`), and the total owed duties (`owed_count`) across every serving
  child generation, including cutover candidates, and the host stream. The link helper
  reads both from the host's node view and sends them in `MoveReport`. Status uses the
  current incarnation's latest report; until that report the count is zero. The count
  affects neither health nor placement.
  Each host also tells the controller the public names of the Places it holds, one `WebName`
  per name: the Place, the name, whether the Place serves, and what its certificate on this host
  waits for. A Place serves when its run is ready, or when it stopped clean and starts at the next
  request. A failing Place, and one that another holder deposed, does not. The certificate is
  `Proxied` (the host's proxy ends TLS), `Installed(end)`, `RefusedRow(reason)`, `Ordering`
  (DNS-01, which does not depend on where the name points), `NeedsAddress` (HTTP-01 and
  TLS-ALPN-01, which need the name to point at this host) or `NoIssuer`. The name's own
  certificate or its parent's wildcard counts until it ends.
  The link sends these names as changes, `WebNames { base, after, rows, gone }`, each in one
  datagram. `base` and `after` mark the sets before and after the change; a mark is the exclusive
  or of the first 16 bytes of each row's SHA-256. The controller applies a step to the set
  `base`, or from nothing when `base` is the empty set, and answers `WebNamesHeld(mark)` with
  what it then holds. The host repeats an unanswered step with every `MoveReport`, sends the next
  one on the answer, and sends an empty step when nothing changed. A controller that holds
  another set, because it restarted or a step came late, gets every name again. The controller keeps the
  names in memory per host incarnation. It takes the names of its own host from the `NodeAsk` it
  already makes once a second.
  In the same way, and as a set of its own (`Records`, `RecordsHeld`), each host tells the Hirsel
  version it runs and, per App, which version admitted the installed release (`HeldRecord`):
  `NoRecord`, `HostVersion`, or `OtherVersion` with that version and why the host cannot admit the
  release again. A controller or host of an earlier version ignores this message. That is why it
  is not part of `MoveReport` or a registration, which such a peer could no longer read.
  From this, status names every App that no other host can take over now. An App is left out when
  a serving host other than its holder runs the version of the record and has not refused the
  release in its present incarnation. Text gives the reason in words. JSON has `stranded_app_count`
  and `stranded_apps` (at most 64), each with `app`, `place`, `node`, `detail` and one `reason`:

  | `reason` | Meaning |
  | --- | --- |
  | `no_other_host` | No other host is serving. |
  | `holder_silent` | The App's host has not told which version admitted it, for example because it runs an earlier version. |
  | `no_record` | The Fleet has no admission record of the release. |
  | `not_admitted_again` | The App's host runs another version than the record names and has not admitted the release again. |
  | `compiler_refused`, `other_rights`, `other_identity` | The App's host cannot admit the release again (`ReadmitRefusal`). |
  | `versions_differ` | The App's host admitted the release, and no other serving host runs its version. |
  | `refused` | A host that could have taken the App over refused it. |

  The controller holds this in memory. After it restarts, an App whose host is gone shows
  `holder_silent`, or `refused` when the record of the Place has a refusal.
  The Catalog, the controller, the journal helper and the launcher each log bucket failures as one
  line per `BUCKET_LOG_NS` (10 s), with counts by error class and at most three example
  Place numbers, and log one line when a whole window passes with none after a failure.
  `hirsel fleet drain NODE --state DIR [--wait[=DURATION]] [--json]` prints the
  acceptance and its receipt and exits 0. With `--wait` it then asks for the receipt's
  record every 200 ms on a new connection and prints the record once it is completed. It
  exits 75 when the receipt is refused as stale, when the controller stops answering for
  5 seconds, or when DURATION passes first; the same command then rereads the drain.
  It exits 1 when the drain was ended first. A node the roster does not hold exits 1.
  `hirsel fleet drain NODE --end --state DIR [--json]` ends the drain and exits 0, also on a
  node that is not draining.
- **App names.** With `DIR/identity/dns.hdata` present, the controller points one DNS name per
  App at the host that holds the App. The file is a `host_v1.FleetDnsSteering` with
  `address_zone`, `provider` and `edges`. The provider is `Cloudflare(zone_id, token)` or
  `Route53(hosted_zone, access_key_id, secret_key)`, as in `host.certs.dns`, and its credential
  is a value in the host vault, `Sealed("NAME")`, that `hirsel secret set NAME --state DIR`
  stores. The launcher checks the file and hands the credential over as
  a secret right: a Cloudflare token in set 2, a Route 53 key pair, key id included, in set 6.
  Each edge has a roster `node` and a list of public `addresses`. An IPv4 address produces an A
  record and an IPv6 address produces an AAAA record. Each address belongs to one node.
  - *Which name.* An App's own name is the one that `fleet.web_names` records for its Place,
    else the alphabetically first name inside `address_zone` that the App declares and no other
    Place has. The controller writes no other name. Any other name of the App, inside the zone or
    outside it, is a CNAME that the operator makes once and that follows the App's own name. A
    wildcard for created Places (`*.<suffix>`) is such a name.
  - *When it moves.* The controller publishes the holder's addresses only after the holder
    reports that it serves the name with a usable certificate (`Proxied` or `Installed`) for the
    App's own name and for each wildcard the App declares. Until then the name stays on the old
    host, and the status says what it waits for. A name without any live address is published as
    soon as the App serves, because HTTP-01 and TLS-ALPN-01 need that.
  - *Order.* The record of a name in the control Store, `fleet.web_names`, holds every address
    that may be in the DNS. An address enters the record before the provider call that publishes
    it. The old addresses are removed after the provider confirmed every new one, so the name
    never loses its last address in a move. An address leaves the record when Route 53 reports
    `INSYNC` for its removal (or 60 seconds passed, when a restart or a lost reply hides the
    change), and then the record's lifetime of 60 seconds passed. A failed call may have applied, so
    the controller repeats it.
  - *The old host.* While a browser still has the old address, the old host answers a request for
    the App with `503`, `Retry-After: 1` and the body `{"refused":"place_stopped"}`. Hosts do not
    forward requests to each other.
  - *When a name ends.* The names of a removed Place are withdrawn, and then another App can take
    them. A name that the App no longer declares is withdrawn after 10 minutes.
  - *What stays.* The controller changes only addresses that it recorded. An address that
    something else wrote at the name stays, and so does a shared record that listed the hosts of the
    Fleet. Such a record keeps its last addresses, also those of hosts that are gone, until
    someone deletes it. A file with the field `record_name` is refused: remove the field.
  - *Lifetime.* A new set or record gets a TTL of 60 seconds. Route 53 keeps the TTL of a set
    that exists, so give a set you made yourself a TTL of at most 60 seconds, or delete it first.
  - Without `dns.hdata` the controller publishes nothing. The operator points each name at the
    App's host. `hirsel fleet status` lists every web name with its host, its certificate and its
    DNS state, first those that need an operator, up to 64, and the total (`web_name_count`,
    `web_names`). The states are `published`, `moving`, `waiting`, `alias` (make it a CNAME of the
    name in `dns_detail`), `outside-zone`, `by-hand`, `no-address` (`edges` has no address
    for the host), `taken` and `failed`.
  - Laws `an_app_name_follows_its_host` and
    `an_app_name_waits_for_its_wildcard_and_stays_with_its_place`.
- **DNS in a drain.** A drain is accepted at once and does not wait for the DNS. It completes only
  when no App name has an address of the host any more, which includes the lifetime of the
  removed record. `names` of the drain record lists the names that remain. Without
  `dns.hdata`, and for names that the controller does not write, the operator changes the DNS and
  waits for its TTL before stopping the host. Law
  `a_drain_ends_when_no_browser_can_find_the_old_host`.
- **Routing.** Durable intent travels over scoped `CoverSet` subscriptions; volatile placement
  snapshots and deltas carry `(issuer_epoch, seq)` plus per-key monotone range generations
  (`merge = max(parent_a, parent_b) + 1`), bounded redirect hops and full snapshot repair on
  cursor gaps.

## FLT-5: Dedicated `Directory[K]` Places (Archetype B)

Fleet and the SFU use the same `Directory[K]` package. It depends only on std, Store
and Runner. Each partition is a dedicated durable Place with its own writer and Store
identity. Controller takeover or a Fleet disruption freeze does not suspend its leases.

### Partition and holder

A partition owns the closed interval `[min_key, max_key]` in the canonical
order-preserving `std.codec.Key[K]` encoding. A key outside it gives `OutOfPartition`.
Its `<name>.meta` cell records the partition identity and bounds, drift bound,
default lease and cap, greatest granted duration `L_max`, and writer epoch
`dir_epoch`. A reopen uses the recorded configuration and refuses a mismatch.
The `<name>.leases` table records each key's term, holder, grant duration,
writer epoch, last head and holder samples, renewal sequence, exclusion
deadline and application payload.
The row distinguishes a first-renew window, an active term and a retired term.

The holder is the catalog's enrolled node and incarnation plus a fresh certified
session key held exclusively by the launch that owns the grant ledger. The Place's
`bind` verifies the issuer, directory namespace, current host assignment, role and
possession of the key by channel-bound or one-use proof. It binds a stable `Caller`
to that owner. The holder lease identifies the verified key by its 32-byte digest.
Each entry checks current eligibility and the bound caller. A mutation
compares the expected term and, for an incumbent operation, the recorded holder in
the same transaction. A holder can reconnect with that key while it owns the ledger.
Closing the room or losing the ledger retires its term locally. A new launch needs
its own key even within the same host incarnation.

Clients authenticate the directory endpoint and require the expected Store identity.
Cross-host writer succession uses the Store's `objects@1` claim under `ClaimAuth`.
A `log@1` writer reopens on the same host. Operators must never run independent
byte copies of a directory Store as the same authority.

```hirsel
pub type DirectoryConfig: codec + key + send {
    partition_id: u64,
    drift_ppm: u64,
    default_lease_ns: u64,
    max_lease_cap_ns: u64
}

pub type LeaseGrant: codec + key + send {
    term: u64,
    lease_ns: u64,
    wait_ns: u64,
    dir_boot_ns: u64,
    dir_epoch: u64,
    seq: u64
}

pub type HolderLease: codec + key + send {
    holder_node: u64,
    holder_incarnation: u64,
    session_key_digest: Bytes,
    term: u64,
    send_boot_ns: u64,
    lease_ns: u64,
    expires_boot_ns: u64
}

pub type DirError: codec + key + send = Stale(u64) | Held(u64) | Quarantined(u64) | DriftExceeded(u64, u64) | OutOfPartition | InvalidConfig | Unknown | StoreErr
```

### Normative rules `D1`–`D6`

- **D1 (Request and durability).** The exclusive Runner head supplies the writer-open
  session and stamps each participating call once with its own boot reading after
  receipt, retaining both across transaction retries in that open. Only the head
  supplies directory and takeover time. Directory mutations use Runner's
  **Unrecovered calls** (H5). The reply follows durability of the transaction
  that processed the request. Each result
  binds to the original request on its connection, including key, owner, term,
  sequence and local send instant at the caller. After possible dispatch a lost
  reply is `LocallyUnknown`. The client never resends it or counts it as a lease.
  A caller resolves an uncertain claim by reading the row. A late reply cannot
  reactivate a term the caller has retired. [Runner H5](../../core/programs/runner/RUNNER-SPEC.md)
- **D2 (Lease clocks).** The head and holders measure lease time on
  `std.clock.boot_ns(clock)`. Exclusion assumes every participating clock advances
  through suspend and at a rate in `[1 − d, 1 + d]` relative to elapsed real time.
  No host clock source establishes that bound. If a holder's boot clock freezes
  while a successor takes over, both can serve on resumption for the remaining
  old lease, at most one lease on the resumed clock. Repeated freezes give no
  elapsed-real-time bound.
- **D3 (Exclusion).** For duration `L` and fractional bound
  `d = drift_ppm / 10⁶`, the wait is `W(L,d) = ceil(L × (1 + d) / (1 − d))`
  in the promised duration unit. A holder stops at its original request's send
  instant plus the granted duration. The head starts exclusion at its D1 stamp,
  which is at or after that send. Even at the fastest head rate, the wait covers
  `L / (1 − d)` of real time. Grant instants retain nanosecond precision. For
  a whole-millisecond wait, round the duration up to milliseconds before adding
  it to the instant. Keep the maximum outstanding exclusion deadline across
  renewals and duration changes. Check term and epoch increments, waits and
  deadline sums for representability before issuing a grant or changing state.
  Overflow refuses the operation.
- **D4 (Every writer open).** Before admitting calls the exclusive writer runs
  takeover, increments the durable directory epoch and starts a new session in
  its own boot domain. It quarantines the entire partition from the open instant
  for `W(L_max,d)` using D3's duration unit. The wait at genesis is zero.
  During quarantine a conflicting claim returns `Quarantined`. Only the recorded
  incumbent that still owns the live ledger may first renew in the new domain,
  with a fresh sequence. That renewal establishes a new D3 exclusion. A new
  term must wait out both it and the quarantine. Boot deadlines from distinct
  writer opens are never compared.
- **D5 (Admission checks).** Require `0 ≤ drift_ppm ≤ MAX_DRIFT_PPM < 10⁶`
  and `0 < default_lease_ns ≤ max_lease_cap_ns`. A zero duration request takes
  the partition default. Refuse a request above the cap. On claim and renew,
  refuse a declared holder drift greater than the recorded bound. Refuse a
  regressing sample within the same clock domain. For comparable head and holder
  deltas `D` and `H`, when `D` exceeds the bounded round trip `r`, require both
  `H × (1+d) ≥ (D−r) × (1−d)` and `H × (1−d) ≤ (D+r) × (1+d)` by exact
  integer comparison. These checks report invalid configuration or incompatible
  observations. The actual clock rates remain a deployment assumption under D2.
- **D6 (Term and sequence).** A claim compares the expected term (`Stale(current)`
  on mismatch) and requires the previous exclusion and any first-renew window
  to have ended (`Held` while either holds), subject to D4. It atomically
  advances the term and records the bound holder. For a claim that grants a
  lease, D3 applies immediately. A cascade claim gives zero
  forwarding time and reserves one configured home renewal interval from the
  head stamp for its first renew. The success reply identifies the new term and
  reports the remaining first-renew window. Both `Held` and `Quarantined` report
  the remaining wait measured at the head, for retry scheduling. Those durations confer no lease.
  A renew sequence must strictly exceed the last accepted sequence in that term.
  Refuse repeats, lower sequences and ordinary current-domain mutations after
  expiry. Only a timely first renew can activate a claimed cascade term. An
  expired or retired incumbent must reacquire by claim. Every positive grant
  raises `L_max` to at least its duration in the same durable transaction.
  Release retires the holder while preserving exclusion for outstanding child leases.

### Cascade home profile

| Setting | Default | Applies to |
| --- | --- | --- |
| Home lease duration | 24 s | Requested term lease |
| Home renewal interval | 8 s | First-renew window and subsequent renewals |
| Directory takeover budget | 8 s | Home failover qualification |
| Partition `drift_ppm` | 1,000 ppm | Same value as the [CAS deployment setting](sfu_cascade.md#settings) for head, home and edges |

Home failover also depends on directory and transport delays. Edge discovery
and restoration of forwarding follow [CAS-5 and CAS-7](sfu_cascade.md).
Senders recheck the boot deadline at socket handoff and latch closed on a detected
post-send stall.

## FLT-6: Code trust, revocation clearance, transport and bucket boundaries

- **Transport.** Pinned [QUIC](quic.md) (`quic@3`) using SPKI netmap pins directly (no fleet
  CA). Every peer-authenticated request verifies the connection's authenticated pin via
  `quic.peer_pin` and binds it to the claimed peer **node identity** (`NodeId`) against the
  current enrolled roster/netmap pin set — never accepting an unverified peer-declared `NodeId`
  from application framing — with bounded live-session lifetime so revocations take effect on
  active connections.
- **Release objects.** A bucket host publishes each release it assembles before it records
  it. The launcher's publish helper writes every object of the recipe's closure to
  `PREFIX/code/objects/<kind>/<hash>` and then the recipe to
  `PREFIX/code/objects/recipe/<recipe>`, each with `If-None-Match: *`, where an existing
  object is success. A present recipe object therefore means that its whole closure is
  present, and a host that finds it present writes nothing. Before each PUT the helper hashes
  the bytes it read from the host's code store under the kind's content hash and fails the
  publish when they do not match the name. A HEAD answered 403 (a credential without
  `s3:ListBucket`) proves neither presence nor absence: the helper treats the object as
  absent, so a prior recipe answered 403 covers nothing and a member answered 403 gets its
  create-only PUT. The launcher answers an assembly
  only after the recipe object is present. A publish that fails refuses the deploy
  `CodeMissing`, and no release is recorded. Hosts fetch missing objects by digest from the
  bucket and pass them through the launcher's `Admit`, `Need`, `AdmitData`, `AdmitEnd`
  exchange (RUNNER-SPEC §14.12.4). The assembly worker hashes each object it receives.
- **A release the Fleet asks for.** No operator is connected to send such a release's objects,
  so the host reads each one it lacks from the bucket, in this order: site files, the recipe,
  the code objects. The Catalog names the objects and the launcher runs `code_publish` to read
  them. Whoever stores an object checks it against its hash: the asset stage a site file, the
  Catalog the recipe, the assembly worker a code object. `host.operator.admission_ms` limits
  the time without progress, not the whole fetch. An absent object, a host without the bucket
  key and a failed read fail the request with class `Store`, an object with other bytes than its
  name with class `Invalid`; the text names the object.
- **Site files and admission records.** In the same helper run, after the recipe, the helper
  writes each file of the release's asset generation to `PREFIX/code/objects/asset/<sha256>`.
  It takes the file list from the generation's manifest, which must hash to the generation the
  Catalog names, and refuses a file whose bytes do not have the manifest's length and hash. It
  reads each file in 64 KiB pieces, once to check it and once to send it, so a file's size does
  not decide how much memory the helper needs. The Catalog of an enrolled bucket host then signs one
  **admission record** for the release and the launcher writes it to
  `PREFIX/code/objects/admission/<sha256>`. The record names the App's group, the approved
  registration (with its asset manifest and grants), the recipe, the assembly and Describe
  digests, the approved Place templates, and the serial number and digest of the installed
  release's record. It is signed with the Catalog's
  Ed25519 key over `hirsel.admission.record\0` and the record's bytes, and a reader checks its
  digest, key and signature. An upgrade uploads its record while the release prepares and
  starts the cutover only when the bucket holds it; a first install waits for it before it
  waits for its Store. If the upload fails or does not answer within `admission_ms` and
  5 seconds, the deploy fails and the installed release keeps serving. The Catalog keeps the
  record's serial and digest with the installed release. A record whose release was not
  installed stays in the bucket and no later record names it. Place releases and recovered
  releases have no record.
- For a standalone seat on the launcher's local bucket, the provider checks version
  protection and issues a process-specific Store credential confined to the assigned
  `place/<P>/`. The launcher revokes it on process exit. If the provider cannot confirm
  revocation, the launcher stops the local bucket to fence its in-memory grants. A
  streamed process receives its object link and bucket coordinates without a credential.
- **Bucket credential boundaries (L1 minimum):** (1) the bucket keeps every overwritten or
  deleted object as a noncurrent version for at least
  [`fleet.bucket.recover_days`](../operator-settings.md#fleet-bucket-recover-days), and the seat
  credential cannot delete a version. The controller checks the bucket's versioning and
  lifecycle rules at every start and hourly, and refuses a bucket with a rule that reaches
  the code prefix `PREFIX/code/` and expires a current object or transitions any object
  there (a noncurrent expiry may reach it: no object under `code/` is ever overwritten or
  deleted, so none becomes noncurrent), a bucket host probes its seat credential at start,
  and no Hirsel process deletes a version or writes the bucket's configuration; (2) only pinned controller candidates hold write access
  to `fleet@1`'s prefix; (3) every bucket host's worker credential may read and create
  objects under the code prefix (`s3:GetObject` and `s3:PutObject` on `PREFIX/code/*`) and is
  given no delete there. Only the launcher's publish helper writes there, and only to create,
  so no Hirsel process overwrites or deletes a code object. A host that holds the credential
  and ignores this can overwrite a code object or create one with wrong or missing content.
  The bucket keeps the overwritten bytes as (1) says, and every reader hashes what it reads
  against its name. Such a host can therefore make code unavailable, as it can a Place's data
  with the same credential, and cannot make another host run a recipe the operator did not
  approve; (4)
  `certs@1`'s prefix holds serving keys and account keys only as wrap blobs under the
  edge KEK (FLT-9), so bucket read access alone yields no key; (5) a restore of Place P
  reads `PREFIX/place/<P>/`, the code prefix and its pinned pool and nothing else: its own
  read-only principal holds `s3:GetObject` on
  `PREFIX/place/<P>/*` and `PREFIX/code/*`, and on `<pool root>*` when P's pin names a pool
  (the root built from the pin under this Fleet's base, and no other custody's pool), and
  `s3:ListBucket` only under `PREFIX/place/<P>/`, with no write or delete anywhere, and
  `hirsel fleet restore-source --place P` prints that policy and the pool root. A code
  object the restore cannot read is `Corrupt`. A retired Place's tombstone pair and its
  receipt's name, digest and length come from its `Retained` removal row and nowhere else;
  the same command prints them from the row, with no bucket request and no LIST; (6) a
  fork's worker (a point reader or a Bucket founder) holds no bucket credential,
  `Net`, resolver, checkpoint key or `BASE_SIG` material. It reaches the bucket only over
  [fork links](#the-seats-journal-slot) to the host's journal helper, and only the journal
  helper signs fork requests. With `B` the enrolled prefix:

  | Principal | Link grants (roots computed by the helper) | Never |
  |---|---|---|
  | Point reader and live-parent founder plan | `place` link, `B place/<Psrc>/`: any key → `Fetch`, `FetchRange`, `FetchChanged`, `Head`. On the custody pool root, any key → the same four. `code` link, `B code/objects/`: the assembly closure's named keys only → the same four | Listing, any write, delete, `EraseVersion`, other Places, the stream root, scratch, `fleet@1`, `certs@1` |
  | Pinned-cut plan (`CutPlan`, `place == 0`) | `place` link, `B cuts/<fleet_tag>/<own tenant_tag>/<cut_key>/<generation>/`: named staged leaves only → `Fetch`, `FetchRange`, `FetchChanged`, `Head`; custody pool root: any key → the same four. `code` link: named assembly closure → the same four | Any write, delete or list, including `S3ListUploads`; parent Place, other cuts, generations or tenants |
  | Founder found (`place == Pchild`) | `B place/<Pchild>/`: any key → `ListObjects`, `ListUploads`; the planned keys → `Fetch`, `FetchRange`, `FetchChanged`, `Head`, `PutConditional`, `PutIf`, `Upload`, `Part`, `CompleteConditional`, `Abort`. On the custody pool root, only the planned pack keys admit reads and create-only writes | Unconditional `Put` or `Complete`, `Erase`, `EraseVersion`, the parent, code, the stream root, any other Place |

  A worker launch carries the bucket coordinates and its fork links in set 3 and never
  `SEAT_CRED`, `SEAT_CRED_MATERIAL`, `BUCKET_READER` or `Net`; a launch carrying both a
  credential and a link is refused. A fork link carries no `SlotSign` ask. The founder
  writes nothing outside its reserved child and deletes nothing anywhere; an orphan is
  reclaimed only by Fleet removal.

### Unattended releases

A pinned `hirsel deploy` uses the operator credential for the complete release.
Creation, admission and registration are transitions of the same durable member
request. The client follows each transition and submits the host's exact decision
digest. The host checks approval authority, policy, content, trigger fates and the
observed predecessor as before. With `host.operator.require_approval=1` the host
holds each member of a deployment revision at its last step before the installed
release changes: an update once it is prepared, and a first release at its
registration. A member that asks for nothing new is held too. A member that an
accepted parked release started is not. One
[decision](cli.md#deciding-a-held-deployment) covers every held member. `--yes`
supplies it with the same credential if authorized. `--plan` stops before saving the revision. The revision and member
receipts survive interruption, including release job results. A retry sends only
missing objects and follows the original operation through placement and readiness.
The low-level publication modes below are also used by development tools.

`fleet_ask publish DIGEST MODE` deploys a saved release. The mode says which decisions it may
approve without a person:

| Mode | Approves |
|---|---|
| `review` | None. |
| `approve` | A decision that adds no `Net`, `Env`, `Dir`, `Secret`, `Foreign` or `Exec` grant, and holds no class change, migration or held trigger. This applies to a first release too. |
| The digest of a decision | That exact decision, unless it has held triggers. |

Removing a grant, or keeping a `Net` rule with fewer addresses or ports, adds none. Memory and `Cores` counts
are not grants of these kinds.

A member that waits is reported with state `held`, each added grant in `message` and `asks`, and
the digest of its decision in `decision`. The command exits 75 and the installed release keeps
serving. A digest of another decision approves nothing: the member is reported as `refused` with
its current decision, and the command exits 1. Once the named decision is approved, later members
of the same release are treated as with `approve`.

### Membership and peer links

The `fleet_kernel@1/roster` module defines operator invitations, joins, drain intent and
revocations. Fleet's `host_links` module persists those changes in the control Place's
`fleet.roster` cell. Token redemption assigns the NodeId to the verified SHA-256 SPKI pin and IPv4 or IPv6
listen address. The joining host starts with the controller's enrolled
row and its own private key. It dials the controller and presents its catalog incarnation
over mutually pinned QUIC with ALPN `hirsel-fleet-6`. The roster row includes the optional
domain and Compute ingress and egress rates from enrollment (COMP-10); earlier wire rows are not
accepted. The controller compares the NodeId
in the request with the enrollment for the authenticated connection pin. It acknowledges
the join after the Store durability barrier. Retrying the same incarnation returns the same
row. A lower incarnation is stale and a revocation is terminal.

The roster is keyed by NodeId. At most
[`host.fleet.transport.members`](../operator-settings.md#host-fleet-transport-members) rows
may be live at once; a revocation tombstone does not count toward that bound, so a revoked
host frees its place for a new NodeId. A known NodeId, live or revoked, or a previously
assigned pin refuses a new enrollment; a revoked NodeId never enrolls again. Only the
controller publishes rows. For each NodeId the highest committed revision wins, including
when a tombstone arrives first. Peers poll one row per request, the row of the lowest NodeId
above the last one they installed, wrapping to the lowest, so recovery from a lost update
uses bounded requests. Volatile health
observations carry the controller incarnation and observation time. A delayed observation
cannot replace a newer one. Fleet supplies a single suspend-inclusive timestamp to
`fleet_kernel@1/health` for each decision and observation. Health has no role in placement
authority or directory leases.

Each host binds its Fleet transport profile when it opens the peer links.
[`host.fleet.transport.max_idle_ms`](../operator-settings.md#host-fleet-transport-max-idle-ms)
bounds QUIC idle time.
[`host.fleet.transport.max_datagram_frame`](../operator-settings.md#host-fleet-transport-max-datagram-frame)
must fit the base path MTU and carry the largest Fleet envelope.
[`host.fleet.transport.max_gaps`](../operator-settings.md#host-fleet-transport-max-gaps)
and [`host.fleet.transport.congestion_controller`](../operator-settings.md#host-fleet-transport-congestion-controller)
use QUIC's flow policy. Fleet advertises zero streams and needs no stream grants.
[`host.fleet.transport.connections`](../operator-settings.md#host-fleet-transport-connections)
and [`host.fleet.transport.unvalidated`](../operator-settings.md#host-fleet-transport-unvalidated)
must fit QUIC's CID routing and initial tables.
[`host.fleet.transport.datagram_bytes`](../operator-settings.md#host-fleet-transport-datagram-bytes)
must fund one largest frame in a receive round.
[`host.fleet.transport.retry_policy`](../operator-settings.md#host-fleet-transport-retry-policy)
is checked against the unvalidated limit.
[`host.fleet.transport.max_mtu`](../operator-settings.md#host-fleet-transport-max-mtu)
bounds path discovery. The same profile supplies the listener and every dial on the host.
A connection becomes a Fleet link only after authenticating the roster pin and confirming
the negotiated path and peer frame can carry the Fleet envelope.

Each host uses one UDP socket. Workers dial the controller and the lower-numbered worker
in each worker pair. Withdrawing a row closes its live handle and removes its pin from
incoming handshakes. A pinned control connection can survive repeated authority renewals.
The dialer sends authenticated keepalives within the idle budget. Only membership,
authentication, witness and confirmation traffic can recover an expired session. A link,
a health sample or a keepalive cannot authorize an application operation.

The helper and the controller's local route owner each draw a fresh 16-byte nonce at
startup and keep one outstanding challenge with a positive, increasing number. They
record suspend-inclusive boot time before sending it. Retries every second retain that
number and start time. An unanswered challenge is discarded at 30 seconds. After an
answer, renewal starts ten seconds from the original send, sooner if an unconfirmed
grant requires a new snapshot. Accept the newest outstanding challenge exactly once,
strictly before the original send plus 30 seconds. Replay, rollback and arithmetic
overflow cannot extend this interval.

Each side checks current local confirmation and the named members on application RPC,
Place requests, replies and hints, Compute and Place data. A late timer cannot authorize
a send or a received frame after suspend. Expiry withdraws the routes and closes their
dependent channels. With the controller unreachable, even otherwise healthy peers can
lose service. The bound is local. Global withdrawal needs acknowledgements unless an
independent clock-rate bound establishes expiry. Previously submitted Store operations
can still commit. Connection changes never transfer Store tenure.

Each failed dial waits at least 250 milliseconds
before retry. Application RPCs and lossy `Advanced` reader hints carry up to 1,024 bytes on a
`hirsel-fleet-6` QUIC datagram. A link's 192 KiB send budget admits a burst of 64 maximum-size
RPCs into an empty queue. When a datagram's charge exceeds the remaining budget, the call returns
`Transport(Limit)` without queuing it. Delivery can be lost or reordered, and `hirsel-fleet-6`
grants zero streams. Callers own reply correlation and any retry appropriate to the operation;
readers follow an `Advanced` hint by calling `fresh`.

### Reliable Place-data links (`hirsel-place-data/2`)

Ordered cross-host Front and Wire sessions (such as a remote reader write leg in
RUNNER-SPEC §16.6) use a distinct mutually pinned QUIC data profile with ALPN
`hirsel-place-data/2`, separate from `hirsel-fleet-6` and `hirsel-compute-2`.
Both the QUIC endpoint and the Front require this version. A previous profile
cannot open a data link or register a route. Upgrade both hosts and the Front
together before enabling remote legs. There is no protocol fallback.

- **Shared identity, isolated connection and budgets.** `hirsel-place-data/2` shares the host's
  UDP socket, enrollment identity and roster SPKI pins, and closes whenever the peer's roster row
  changes incarnation, is revoked, or loses its verified `hirsel-fleet-6` session. It uses its
  own QUIC connection with zero datagram grants and explicit finite bidirectional stream count,
  per-stream window, per-link window and send-byte budgets; `hirsel-fleet-6` remains strictly
  zero-stream datagram-only and never shims streams over lossy datagrams.
- **Reserved control stream and ordered session streams.** Each `hirsel-place-data/2` connection
  reserves one bidirectional control stream (`PlaceControlStream`) with dedicated send and read
  allowance for link health and tenure revocations. Every admitted logical session occupies one
  ordered bidirectional stream (`PlaceSessionStream`) drawn from the remaining finite stream
  grant. Session data leaves the control allowance free within one link window, or within
  `send_bytes` if that is less. An answer to an open or a close that finds no room is kept and
  sent when the stream becomes writable.
- **Session end.** A session ends with `SessionRefused` or `SessionClose`, the sender's last
  message, sent with FIN. The sender reads and drops what still arrives. The receiver resets its
  own half once it has read that message, so both halves end and the stream returns to the grant.
- **Control protection and bounded shares.** Place-data connection count is capped so Fleet
  control retains its member slots. Each link enforces a per-Place active stream cap, and each
  drive round commits Fleet control packets before releasing at most one bounded Place-data
  burst (`round_bytes`), bounding aggregate NIC and receive work so bulk data cannot starve
  Fleet control.
- **Admission and authority.** Opening a `PlaceSessionStream` requires actual route authority,
  a live roster member at the expected roster incarnation, and the serving host's live durable
  Place tenure `(epoch, holder)`. Links, sessions and the authorities held for them are bound to
  roster incarnations. A roster pin authenticates the peer host only and never confers a
  Wire Caller, reader-hold right or owner stamp. A target tenure change or withdrawal resets
  sessions bound to the old tenure, drops every route authority granted under it and signals
  revocation on the control stream. A new tenure admits only authorities granted to it. The
  serving host holds each route authority by peer and route epoch, bound to the peer's
  incarnation, and accepts only authorities issued by the Fleet controller, the `HC-8`
  route-authority issuer. A grant sent again unchanged binds its authority to the peer's current
  roster incarnation. Revoking one authority resets the sessions admitted under it and
  refuses its reconnection, while sessions under the peer's other authorities continue.
- **Controller issuance.** The controller issues one route grant per reading peer and Place
  when it admits that peer's reader plan. A grant names the Place, its directory key, the
  serving node and the peer, each with its host incarnation, the Place tenure `(epoch, holder)`
  and a route epoch that only rises for that peer and Place. The controller signs the grant with the
  Fleet key and that signature is the route authority's token. The grant is durable in the
  control Store before it is sent. The controller sends it to the serving host and to the
  peer; each host verifies the Fleet signature and that the order names its own node and host
  incarnation before its link helper applies it. The peer dials the serving node at that node's
  roster incarnation, and the serving host admits the peer at the peer's. Each refuses a grant
  whose incarnation for the other end differs from that end's roster incarnation, unless that end
  runs the controller.
- **Selective revocation.** The controller revokes a grant, durably and with a signed
  revocation, when the peer leaves the reader plan, when either incarnation changes, or when
  the Place's serving node or tenure changes. It resends unacknowledged orders every second and
  refreshes acknowledged ones every 30 seconds. A host keeps the highest route epoch it has
  seen revoked for each peer and Place and refuses any grant at or below it, so a grant that
  arrives after its revocation installs nothing.
- **Confirmation.** Each controller batch selects admitted participants and the latest
  marks for each requesting endpoint from one control Store version. A mark binds the
  reading peer, Place, purpose, route epoch, revocation bit and SHA-256 of the entire
  framed grant input. The controller commits the ordered SHA-256 digests of the framed
  confirmation inputs to the control Store under its writer claim and waits for durability
  before signing any answer. This includes the controller's own serving role. A failed
  or ambiguous write releases nothing. A successful earlier heartbeat is insufficient.
  When the catalog of the controller's own host does not answer, the controller checks the
  signature of its own confirmation itself, so its links to the other hosts outlive that host.
  The signed confirmation binds the Fleet public key, controller and committed controller
  incarnation, Store version, recipient and incarnation, boot nonce, challenge, ordered
  participants with pins, revisions and status, and ordered marks. The recipient checks
  the complete snapshot before replacement. Unchanged grants keep their live sessions.
  Missing or superseded grants are withdrawn. A helper starts empty and cannot install
  a grant from its signature alone.
- **Signed bytes.** Ed25519 signs two consecutive length-prefixed byte strings, each
  with a little-endian u32 byte count. The first is ASCII without a terminator,
  “hirsel fleet grant v2”, “hirsel fleet revoke v2” or “hirsel fleet confirmation v2”.
  The second is the standard value codec encoding of the corresponding `RouteOrder`
  including its variant. Both grant and revocation name the two endpoints, Fleet and
  purpose. A reader grant never authorizes publication. A larger confirmation travels
  in authenticated datagrams with a shared SHA-256 digest, exact total and contiguous
  offsets, at most 960 payload bytes per part and 1 MiB total. Missing, mixed and
  incomplete answers confer no extension.
- **Takeover.** Grants and revocations are rows of the control Store, so a successor
  controller resends them with their original signatures. It never reuses a route epoch: the
  highest row for a peer and Place is kept while the Place exists, revoked or not. It issues
  only against the Place's current durable serving node and tenure.
- **Helper and ingress.** The link helper and the ingress Front directory are joined by one
  launcher-provided stream, and possession of that stream is the helper's authority over the
  directory's remote routes. Over it the helper registers and withdraws the route of each
  installed grant it dials, opens a `hirsel-place-data/2` session for each leg the ingress
  offers, and asks the ingress to dial the local holder for each session a peer opens under a
  grant it serves. It rechecks the grant, tenure and session on every frame in both
  directions and ends the leg when any of them no longer holds. A helper without the stream
  resets every session and registers nothing. Once the helper observes stream loss it
  discards queued ingress notices and clears both pending and registered routes, even
  if the data channel remains healthy. The helper exits. Its successor starts empty
  and must confirm routes again before advertising them.
- **Ingress expiry.** The helper looks up the installed grant and checks its signed digest,
  both participants, tenure and the live data connection before forwarding. Each verified
  Place-data connection receives a fresh nonzero generation within that helper. A new
  launcher transfer starts empty even when the data connection survives. The helper sends
  the purpose, grant digest, route epoch, generation and exclusive local boot deadline to
  the Front with each registration, dial, acceptance and leg frame. The binding carries
  the grant signature separately. Both sides check expiry again after waits. Renewing
  an unchanged registration preserves its legs. A matching inbound leg renews by its
  transfer-local ID. A withdrawal can retire its own registration after expiry. A stale
  close cannot affect a new session that reused a stream number.
- **Stream delivery.** A launcher that runs an ingress creates the stream when it starts the
  process that hosts the node's routes: the founder controller where one runs, otherwise the
  link helper. That process inherits its end at start and can take it once. The launcher gives
  the other end to the ingress once the ingress is ready, as a transfer of its own
  (launch.md, "Ingress rights"), and the ingress keeps only the stream of the newest transfer.
  A launcher without an ingress creates no stream. When the ingress ends, the stream ends with
  it: the link helper exits and the host starts it again with a new stream, and a founder
  controller exits, which ends its launcher.
- **Per-session loss and refusal.** A stream reset is ordinary per-session loss for that single
  session and never triggers transport replay or disturbs sibling streams. Until a reliable
  `hirsel-place-data/2` data binding exists for a target, the Front directory advertises no
  `RemoteRoute`: callers use an independently authorized public session where that was the
  original designation, or refuse. A `Denied` refusal is terminal and never falls back to
  another carrier.

## FLT-7: Proof-Ready Protocol Kernel contract (`K1`–`K13`)

Every Fleet, Store and Cluster protocol core follows one deterministic kernel shape so that
deterministic simulation, `std.model.conforms`, TLA+/TLC and Veil/Lean proofs share
one canonical transition surface with zero compiler extensions:

```text
pub type KernelOutput {
    state: State,
    actions: List[Action],
}

pub fn step(state: State, ev: Event) -> KernelOutput
pub fn keys(ev: Event) -> List[Key]
```

The Move controller binds [outbox capacity](../operator-settings.md#place-move-max-outbox)
and [settled history](../operator-settings.md#place-move-max-history) at open. Its row must
fit the Store value limit. A reopen preserves outstanding commands and refuses a smaller
outbox that cannot hold them. Only settled IDs may age out. Two parties contending for one
head still require the durable head check.

The move kernel uses a 6 s default barrier window for its timer actions. The live controller
reads heads on its own cadence and does not drive those actions, so the kernel window has
no live operator setting.

The shell owns capabilities, storage, sockets, clocks and step budgets (`bound steps N { step(s, ev) }`).

| Rule | Normative requirement |
|---|---|
| **K1** | `step` takes no capability parameter and is not `waits`; no tasks, channels, finalizers, resource drops or host operations. |
| **K2** | No indirect calls inside `step` or `keys`; dispatch strictly on enums via `match`. |
| **K3** | Every collection in `State` enforces a declared capacity cap. The shell owns `bound steps` / `bound bytes` scopes; `step` contains no `bound` scope. Bound exhaustion is a crash handled by the shell and modeled in the abstract spec. |
| **K4** | `State`, `Event`, `Action`, `Key` and `Obs` are `codec` types ([SEM-10](semantics.md#sem-10-codecs)), giving one canonical byte encoding for tapes, NDJSON and ITF exports. |
| **K5** | Time enters only as typed events (`Tick` / `Timeout`); `step` never reads a clock. |
| **K6** | Ghost and refinement observations leave as `Action::Observe(Obs)`, never read back by the shell for control decisions. Wherever a real `Action` exists, the conformance `Boundary` maps the real action; `Observe` never stands in for an unverified sink effect. |
| **K7** | **K7a:** Safety at durable sinks is clock-free (enforced by `(epoch, holder)` / `term` CAS). **K7b:** Archetype B's lease exclusivity is a separate timed assume/guarantee proof at egress, kept outside the push-button safety kernel. |
| **K8** | Every kernel ships with an independently written abstract specification and a `Boundary` mapping kernel observations to abstract labels. For FLT-2 the executable specification is [`reg_step`](../../core/programs/fleet_kernel/register_model.hirsel), checked with `std.model.explore`. |
| **K9** | Simulation captures `(Event, List[Action])` to a codec trace tape. In production, the shell captures it only under an explicitly enabled tape or trace setting, which may select a sample. |
| **K10** | Monotone advisory state (routing hints, heartbeats, load scores) lives in a separate CALM kernel whose merge is a join-semilattice and never feeds fenced safety decisions. |
| **K11** | **Atomic outbox (and volatile scope).** The shell persists the new `State` and emitted outbox actions atomically before releasing any send/grant action; actions may be delivered more than once and are replayed by id. **Volatile scope (K11-V):** a volatile ledger that persists nothing and releases directly is admissible only where every released execution either dies with its ledger or is accounted for before the slot is reused ([compute.md](compute.md)); durable control changes, limit-right transfers, receiver-committed effects and promised durable completions keep the durable rule at their owning authority. |
| **K12** | **Bounded read set.** Pure `keys(ev)` selects the bounded set of entity and budget keys read at one consistent version and committed conditionally; a fleet of a million Places never enters one `step` call. |
| **K13** | **Total outcomes.** Every shell or sink outcome is fed back as a typed `Event`: `Won`, `Lost`, `Superseded`, `Held`, `Refused`, `Undecided`, `Timeout`, `Duplicate`, `WrongIncarnation`, `LateUnknownId`, `Crash`, `Restart` and `BoundExhausted`. Exhaustion before commit releases no actions. |

## FLT-8: Verification tiers (`T0`–`T3`)

Proof checks run as explicit targets or nightly campaigns and never gate ordinary pre-push
commits.

- **T0 (Deterministic simulation & controller laws).** `hirsel fleet sim`
  drives the production per-Place move kernel, advisory lattice and partitioned `Directory[K]`
  Places across simulated hosts (qualified at 50 hosts) with an independent concurrent
  register, message hold/release, node crash/restart, clock pause, controller kill mid-move,
  zone isolation, Sieve stale-controller laws and Acto desired-state edit laws.
  It runs the simulator in the installed toolchain prefix. An explicit package
  directory selects a source build and admits build overrides.
- **T1 (Bounded refinement).** The Fleet kernel laws require a `Closed` `std.model` graph
  over the production move reducer and claim rule. The world includes the register,
  nodes, an unordered message bag and faults at the K11 persist boundary. Every edge
  matches an enabled `reg_step` action or leaves the abstract state unchanged. Controller
  transitions match through `Observe`. Node-side Continue and CAS match directly.
  Simulation laws can also check traces in-process with `std.model.conforms`.
- **T2 (Unbounded-N inductive proof).** The abstract fencing protocol is proved inductive for
  arbitrary node counts and epochs in Veil (Lean 4). The executable FLT-2 specification
  checks the six fencing invariants separately by exhaustively exploring three nodes, four
  epochs and up to three in-flight claims.
- **T3 (Code extraction gate).** `hirsel lean probe` runs directly on the production kernel
  reducer (`step` and `keys`). Only a clean probe opens forward-simulation extraction to
  Lean; anything the model has no meaning for (such as a runtime operation, a finalizer or an
  indirect call) is recorded as an explicit T3 gap without blocking T0–T2.

## FLT-9: The edge Place (`certs@1`) and the edge KEK

The shared Place this section describes is not built. Until it is, each host runs its own
`certs@1` on its own Store ([CERT-9](certs.md#cert-9-the-host-starts-certs1)).

Every host's ingress Execution terminates public TLS
([Launch H1](launch.md#the-front-terminates-public-tls)). The certificates it serves are
rows of [`certs@1`](certs.md), an Archetype A durable `Place` registered as `fleet@1` is:
Bucket-backed on `objects@1`, placed by a deploy request (FLT-4), and moved under
`ClaimAuth` like any other. Its head CAS is the only fence on certificate issuance
([CERT-2](certs.md#cert-2-one-sender-commit-before-send)). A host that serves alone runs
the same Place on its own Store.

- **Availability.** `certs@1` has one holder. It applies name declarations, issues
  certificates and renews them. Every ingress keeps serving its installed
  certificate set while `certs@1` has no holder or is
  moving, and reads the certificate rows from the bucket
  ([CERT-7](certs.md#cert-7-failure-behaviour)). `fleet@1` being unreachable changes
  nothing at the edge.
- **Who reads it.** `certs@1` answers its certificate and challenge query `edge`
  ([CERT-5](certs.md#cert-5-the-ingress-installs-by-proof)) to one kind of Caller: the
  ingress of an enrolled host. On that host's certificate Place stream, Wire binds
  the private ingress origin from the Front Open. Across hosts, the receiving Front
  accepts this origin only on a mutually pinned link bound to the enrolled `NodeId`
  (FLT-6) whose sending Front identified the exchange as its own ingress dial.
  Forwarding a network client's or group's exchange over the same link confers no
  ingress grant.

A Bare-Box host joining with `hirsel up --join` needs a Bucket in its invitation.
A Fleet that will span hosts must start on an external bucket reachable by every host.

**What enrollment carries.** The token carries the controller’s pinned link address
and identity, the assignment public key, public bucket coordinates, an absolute expiry
in Unix milliseconds and a fresh 32-byte secret. The operator transfers the token
privately. The joining host dials the pinned controller and proves possession of both
the token and its own link key over the requested pin, listen address and catalog
attestation public key. The trusted join helper reads that key from the local
operator socket. The controller commits the consumed invitation, new roster row and
attestation key for that node in one transaction
before returning the node ID. The consumed invitation records its binding (the host's
pin, listen address, catalog attestation key and sealing recipient) and the node,
recovery key and envelope it returned. A proof of the same binding is answered again
from that record as a read, with an identical signed enrollment, even after expiry, so
a host whose reply was lost retries with the same token. If the seat has been revoked,
the same binding is refused as `Roster(Removed)`. A proof of any other binding is
refused as spent. IDs increase past revoked nodes. Invalid proofs, expired tokens
and spent tokens leave membership unchanged. When the controller cannot make its
answer durable after the commit, it sends no verdict and the host exits 75 with the
outcome unknown. The controller stores the public
invitation verifier. Neither the bearer secret nor bucket credentials enter the roster.
The host catalog pins the public seed and the allocated node (RUNNER-SPEC §14.12.1).

A secret reaches a deployed Execution in one way: as an entry grant
([TLS-5](tls.md#tls-5-secrets), [TLS-7](tls.md#tls-7-credential-grants)) of the
Execution that uses it. The grant names a source on that host (an environment variable,
a file, a `dotenv` field, a host-sealed name, or for a `Cred` an instance-metadata or STS source). The
launcher reads the source on that host before the run starts, and the deploy preview
shows the source and policy, never the value ([Launch](launch.md#deploy-preview)). A
Bucket-backed Place's bucket credentials arrive this way, as the `Secret` or `Cred`
its backing takes (RUNNER-SPEC §12.1). The operator, or the machine's own identity
service, puts the value on each host. Fleet never carries it.

**The edge KEK.** The edge KEK is one `Secret` with use `wrap`
([TLS-5](tls.md#tls-5-secrets)), the same bytes on every host of the Fleet. It arrives
on each host from the sealed generations that `host.edge.kek` lists. That setting has no default.
Two Executions on a host receive it and no other: the ingress, and the serving child of
`certs@1` when this host holds it. Neither takes it as an entry grant, because the
number of generations is the operator's and an entry grant binds one source to one
parameter. The launcher reads the sources at every start of either and passes the
generations as secret rights ([Launch H1](launch.md#the-edge-feed)). A secret right is
opaque as an entry grant is, which wrapping an opaque serving key requires.

- On one designated Fleet sealing host, `hirsel secret edge-key N --recipient HEX`
  derives generation N with HKDF-SHA256 under the host sealing root and encrypts it
  to the specified target host. On each target, including the sealing host itself,
  `hirsel secret set edge.N --encrypted` installs that envelope exactly once.
  Each host can unwrap its own copy. Only hosts provisioned from the same Fleet
  sealing root have interchangeable certificate keys. Keep a recoverable backup
  of that root. Recovery keys and envelopes remain outside invitations, joins and
  deploy orders.
- A host whose ingress holds no KEK serves no public name and its status says
  `KekMissing`. A host whose KEK is not the Fleet's fails the proof of every certificate
  row, installs none, and reports each. Other hosts are unaffected
  ([CERT-7](certs.md#cert-7-failure-behaviour)).
- A host that cannot hold the KEK is never a destination for `certs@1`: the holder's
  open refuses `KekMissing` before it claims, and the deploy or move ends as any refused
  open does.
- **Generations.** `host.edge.kek` lists distinct generation numbers, and every
  `certs@1` row names the generation that wrapped it (`kek_gen`). A new generation is a
  secret right, so an Execution takes it at its next start
  ([TLS-10](tls.md#tls-10-rotation), the one exception): each host's ingress restarts
  once, one host at a time, and that restart closes the host's Place streams as any
  ingress restart does. Until the operator asks `certs@1` to rewrap, every row stays
  under the old generation, new keys wrap under it too, and every ingress, restarted or
  not, installs it. The rewrap request names the new generation. The holder's run
  answers it in `certs@1`'s status: `KekMissing` unless the holder has the generation
  ([CERT-6](certs.md#cert-6-keys-at-rest-and-the-edge-kek)). It rewrites each blob under
  the new generation in one transaction per row. An ingress
  that still lacks the generation keeps the set it has installed and reports the rows it
  cannot prove. A generation is removed from `host.edge.kek` only when no row names it.

Laws `certs_one_sender`, `challenge_any_host` and `key_never_clear_at_rest`
([Certs](certs.md#laws)).

## FLT-10: A host runs a Bucket-backed Place

This section specifies how a host holds a Fleet Place. It covers how the host learns
which Place a group runs, how the Place's bucket prefix and credentials reach the group's
serving child, how a Place's prefix is erased, and how the host reaches the controller.
Where it supersedes earlier
sections (FLT-4's "The host's link endpoint" and "Deploy and invite commands", FLT-9's
"What enrollment carries", and RUNNER-SPEC §14.12), no reader of an earlier order, seed,
catalog row or launcher frame is kept: a host or controller that meets one refuses it, and
the operator enrolls or deploys again.

### The signed order names the Place

An order's `Assignment` is `{ group, place, node, incarnation, generation, scope }`. `place` is
the Fleet's Place number, a `u64` above 0.

- **Signed bytes.** `assignment_message(a)` is the ASCII context
  `"hirsel platform assignment v3"`, one zero byte, then `node`, `incarnation`,
  `generation` and `place` as u64 little-endian, the group name's byte length as u64
  little-endian, the name's UTF-8 bytes, the scope's byte length as u64 little-endian, and
  the encoded scope. `move_message` is the context
  `"hirsel platform move v3"`, one zero byte, those fields in that order, then the claim
  as RUNNER-SPEC §14.12.2 lays it out. The contexts differ from every other Fleet
  message's, so a signature over the layout without `place` never verifies as one with
  it. `reservation_message` is unchanged: a reservation holds slots for a group and names
  no Store.
- **Prepare orders.** `prepare_message(o)` is the ASCII context `"hirsel fleet prepare v1"`,
  one zero byte, then `place`, `node` and `incarnation` as u64 little-endian, the 32-byte
  digest of the release's admission record, `attempt` as u64 little-endian, and one byte that
  is 1 for an upgrade of the App on its holder and 0 otherwise.
  `drop_prepared_message(o)` is the same fields under `"hirsel fleet drop prepared v1"`.
- **The host records it.** `AssignAsk` and `MoveAsk` carry `place` and `scope` beside the group. The
  catalog transaction that accepts the order writes both on the group's
  `platform.assignments` row. The Place number a link datagram carries outside the signed
  bytes only routes the controller's answer; the host never reads it.
- **One Place per group, one group per Place.** A group's first accepted order fixes its
  Place for as long as the host's catalog holds the group. An order that names another
  Place for that group, or a Place another group of this host holds, is refused
  `Place(recorded)` and consumes no generation. So a group's recorded Store pair
  (`GroupRow.store_claim`) and its move claim (`GroupRow.moved`) are always claims on one
  prefix.
- **Place numbers are not reused.** The controller never issues a deploy for a Place
  number it has recorded as removed (see "Removing a Place"), as it never reuses a
  `NodeId` (FLT-3). A prefix therefore holds at most one Store in the life of a Fleet.
  The controller's Place table is keyed by number; it is not a fixed array of slots.

Rejected: deriving the prefix from the group name (a group name is a key of one host's
catalog and two hosts or two Fleets' groups may share it, so two Stores could meet in one
prefix); a per-group prefix set by each host's operator (the same fact stated on every
host, which drifts, and an unsigned source for the one value that decides which Store a
claim lands on); reading the unsigned Place number from the datagram (the relay is
untrusted).

### Place identity and the registry

The controller Store `fleet@1` is the one authority for Place identity. A **birth** is
`c` followed by 40 characters of `a-z2-7`, drawn at random when a key is first ensured. A
Place is `(namespace_generation, birth)`. The namespace generation is a random nonzero
`u64` drawn when an administrator approves the namespace. Neither value is ever reused,
and nothing in either names a process, a host or an application.

| Table | Row |
| --- | --- |
| `fleet.place_namespaces[generation]` | configuration (the approved deployment revision), tenant, sponsor, steward, admitted rooms, open, limit, held, operation limit and count, grant count, withdrawal count, revision |
| `fleet.place_tenants[tenant]` | limit and held, over every namespace the tenant funds |
| `fleet.place_grants[(generation, grant)]` | holder Place, rights, scope, ended |
| `fleet.place_scopes[(generation, scope)]` | used, source scope, `ScopeOpen(limit)` or `ScopeClosed` |
| `fleet.place_records[(generation, birth)]` | key, seed digest, room, scope, `Live` or `Retired`, last seated Place number |
| `fleet.place_keys[(generation, key)]` | the key's live birth |
| `fleet.place_receipts[(generation, operation)]` | request digest and the birth or grant it assigned |
| `fleet.place_approvals[request]` | the approval and the generation it made |

- **Ensure.** `EnsurePlace(key, room, seed_digest)` runs in one transaction: it checks the
  caller's grant and its scope, the namespace's room and open state, and the key. An absent
  key gets a fresh birth and charges one Place to the namespace, the tenant and that scope.
  A live key with the same room and seed digest answers its
  birth and charges nothing. A different room or seed digest is `PlacesConflict` and
  writes nothing. Creation starts nothing and needs no host. A fork's child is ensured the
  same way first, so unseated Places and pending forks count against every limit.
- **Operations.** Each ensure or delegation carries a 16-byte operation ID. Its receipt
  commits with its effect, so a retry after a lost reply or a restart gets the first
  answer. A retry of an ensure whose birth has since retired answers `PlaceGone(birth)`. Only a new
  operation ID makes a new birth, and that birth inherits no grant, route, seat or
  receipt. The same ID with another request is `PlacesOperationReused`. Receipts last as
  long as the namespace and are bounded by its operation limit.
- **Scopes.** A scope is one budget, and each grant and each live Place names one. No limit
  and no right follows from who made a grant or a Place. An approval opens scope 1 with the
  namespace's limit. `DelegatePlaces(holder, rights, None)` makes a grant on the caller's
  scope, so any number of copies share one budget. `DelegatePlaces(holder, rights, Some(n))`
  opens a scope with limit `n` and adds `n` to what is used of the caller's scope, in the
  same transaction. Its number is that of the new grant. A scope without that much room
  answers `PlacesScopeFull(limit)`. The sum of live births and open reservations in a scope
  is therefore at most its limit, unless an operator lowers the limit of scope 1 below it.
- **Ending a grant.** `WithdrawPlaces(grant)` removes no Place. Ending the grant that a scope
  was made for closes the scope: every grant on it stops, and the part of its limit that
  nothing uses returns to the source scope at once. When a Place that a closed scope pays
  for retires, its charge returns to the source too. Ending another grant ends only that one.
  A scope reserved out of a closed one stays open until its own grant ends. A caller may end
  its own grant, the other grants on its scope except the one the scope was made for, and
  every grant on a scope reserved from its own, directly or through others. Any other grant
  answers `PlacesUnknown`, as a missing one does.
- **Lifetimes.** The charge, sponsor and steward belong to the namespace. A Place outlives
  the Place, process or grant that created it. Closing a namespace refuses new births and
  leaves live ones as they are.
- **Fence.** A namespace has one fence: the controller incarnation plus the namespace's
  withdrawal count. Each controller start commits a higher incarnation before it serves,
  so every new tenure and every withdrawal raises the fence, and it never falls within a
  generation. A request names the fence its caller last learned. Any other value answers
  `PlacesStale(fence)` to the holder of a grant that still stands and has the right, who
  retries with that value and the same operation ID. Any other caller gets `PlacesDenied`.
- **Requests.** A host sends `PlacesAskFrame(PlacesAsk, signature)` with the caller's
  Place number, grant and fence. The catalog key signs
  `"hirsel fleet Places request v1\0"` and the encoded ask. The controller drops one whose
  node, incarnation, Fleet key or signature does not match the link, and denies one whose
  caller is not seated on that host, at the incarnation that took the seat or a later one. `PlacesAnswerFrame(ask, result, signature)` is signed
  with the Fleet key over `"hirsel fleet Places answer v1\0"` and the encoded pair.
- **How a Catalog asks.** A host's Catalog asks for a program as the root of its namespace,
  with grant 1. It learns the generation, grant and fence from `HeldPlaces`, which any
  seated Place may send and which answers `PlacesUnknown` when no namespace was approved
  for it. A Place holds one namespace, so a second approval for the same holder is
  refused. A key is `u8 parameter length ‖ parameter ‖ application key`, at most 1,280
  bytes, so two `Places` parameters of one root never meet. An application key is at most
  1,024 bytes. The Catalog checks its own program's call grants, and the controller
  decides births and retirements. A retry and a new operation on a key that is live on the
  host are answered there. If the host cannot record a birth it was given, a retry with
  the same operation ID gets the same birth.
- **Rights.** Ensure needs right 1, list and inspect 2, retire 4, delegate 128 and
  withdraw 256. A delegated grant holds a subset of the rights of the grant that made it.
- **Retirement.** `RetirePlace(key, birth)` names the birth, so a retry never ends a later
  one. The root may send it, and so may the host of the Place that ends, also after the end:
  the controller keeps which host seated it last. Any other caller needs the right to
  retire, for a birth that has already ended too. The host resends
  until it gets `PlaceEnded(birth, erasure)`, and refuses a new birth for that key until
  then. If the root is gone and the birth never had a number of its own, only
  `place-retire` ends the record.
- **A birth on its App's next host.** A move brings a birth to a host whose Catalog has no
  rows for it. That Catalog refuses the order as busy and sends `AskPlaceStart(birth)` as the
  root of the namespace, which must be seated there first. `PlaceStartHeld` carries what the
  ensure recorded: key, room, seed and template.
  The App's Places configuration on that host decides everything else, and a room other than
  the recorded one refuses the order. The next copy of the order creates the rows and starts
  the birth with its Permit in one transaction. A birth that is retired, has no Place number,
  or is a fork whose data has not arrived has no start, and the answer is `PlacesUnknown`.
  While a birth is on its way, an ensure, list or inspect that meets it answers busy.
- **Listing.** `ListPlaces(prefix, after, limit)` returns live Places whose key starts with
  `prefix`, in key order from one snapshot, at most 256, with the namespace revision and
  the key to continue after. A key
  live throughout a listing appears exactly once. A changed revision says the namespace
  changed between pages. `InspectPlace` answers a live key or a named birth, retired ones
  included. Neither wakes a Place.
- **Identity on the wire.** A seat, order, reservation and history revision names its
  Place by the 74-byte scope `"hirsel.place.identity.v1" ‖ 0 ‖ le64(namespace_generation)
  ‖ birth`. A seat's group is the birth and its group incarnation is the namespace
  generation, so the Place number binds both. The controller checks the scope against the
  registry's live record in the transaction that issues the seat. A copied or restored
  Place Store carries none of these rows and cannot make a retired birth live.

An administrator manages namespaces on the founder, through the local context:

```text
hirsel fleet places-approve --group NAME --tenant-limit N --operation-limit N --sponsor NAME --steward NAME [--approve DIGEST]
hirsel fleet places-limit --namespace N --tenant-limit N --limit N --operation-limit N --new-places open|closed
hirsel fleet places-list --namespace N [--limit N] [--after KEY]
hirsel fleet place-inspect --namespace N --birth BIRTH
hirsel fleet place-retire --namespace N --birth BIRTH
```

Approval is its own step after `hirsel fleet place`, which never grants it. When the
release creates Places, `fleet place` names `places-approve` as a next step.

`places-approve` reads what it can from the release the root group runs. The
**configuration** is that release's deployment revision, the one the administrator
reviewed. The namespace keeps it as a record of what was approved, and a later release
does not change it. The rooms come from the release's Place classes, and the namespace
limit is the sum of their child limits. The holder is the group's Place. The tenant is the
release's, or `default` when it names none, as for an installed App. The administrator
chooses the tenant limit, the operation limit, the sponsor and the steward.

Without `--approve` the command prints these terms and their digest and changes nothing.
With `--approve DIGEST` it reads them again and approves them only if the digest still
matches. It refuses a group whose latest release is not installed or creates no Places. The
request ID is the first 16 bytes of the digest, so repeating an approval answers the same
namespace. The namespace starts with grant 1, held by the group's Place.

### A Place asks for its number

A host's catalog asks the controller for the number of a registered Place it is about to seat.
The want is `PlaceWant { request, place, group, group_incarnation, hub, node,
incarnation, stream, scope, room, signature }`, with the birth as `group`, the namespace
generation as `group_incarnation`, an empty `hub` and the Place's identity `scope`. It is
signed by the host's enrolled catalog key and travels as `PlaceAsk` on the host's stream
link. The controller's own node hands its wants over the local catalog exchange
(`PlaceNeedAsk`), as many as `fleet.place.batch` per turn.

For a fork the enrolled Catalog sends `ReserveForkWant` on its authenticated link.
Its v1 signed body binds the Fleet, node and incarnation, the child's birth and namespace generation,
identity scope, stream, candidate and derived request and Place number, attempt, generation,
pinned plan digest, expected child StoreId and release binding. Fleet checks the child's
live registry record, both host caps and the node's placement capacity. Before replying with a signed `Reserved`,
Fleet persists the exclusive hold and charges one host request and one reserved node slot.
The hold issues no stream grant or genesis Order. A matching retry can recover it at
capacity. After reopening, the Catalog signs the reservation for its new authenticated
incarnation and current stream in the same root. Fleet checks every other field
against the hold. It renews the hold in place and, if already finished, re-signs
the verified order with the same predecessor and receipt. Fleet records the new
stream in the same commit and retains the original entry for retirement clearance.
A different intent or ordinary want for that number receives `Taken`.
An outstanding hold consumes one reserved slot. A private restored order makes that
slot count as held in the incumbent node's score and drain status. Controller startup
rebuilds both counts from the durable hold and order. The verified terminal pin
removes the slot from node load and transfers the host request charge to retained.

To finish a reservation, the Catalog signs `FinishFork` over the reservation, encoded
pinned plan, exact predecessor and receipt digest. Fleet checks the plan against the
reserved digest and verifies the unclaimed child through its own client at the reserved
Place number. It compares the verified predecessor before committing the signed
`RestoredForkOrder` and stream inventory together. Replaying the same finish retrieves
this private order even after first open has claimed the head. A conflicting finish
cannot replace it. The restored order grants no public route or ordinary genesis.

The founder writes only over a `Found` [fork link](#the-seats-journal-slot) at the held
number, and only the keys the Catalog charged as cleanup debt before the link was
served. The Catalog serves no link for a child that is not the Fleet-signed `Reserved`
hold or for a key not charged. An aborted child is reclaimed by the removal below. A
pending multipart upload under an aborted child is reclaimed only by the bucket's
incomplete-upload lifecycle rule, the same residual as STORE-SPEC §12.11.12; a resumed
founder lists and aborts its own uploads over its link.

The Catalog signs `AbortFork` over the original reservation and its current authenticated incarnation and
returns Fleet's reservation signature. Fleet signs
`Aborted` over the reservation and the durable removal generation. An issued hold
follows the terminal-head path even when founding never wrote a head. A bound head must
match the child's StoreId and release binding. A committed restored order pins the child
StoreId before a public Place row exists. If its head later returns 404, Fleet keeps the
live charge and waits for that child's head before designating an eraser.
The pin transfers the live charge to
retained and deletes the hold. The reservation signature authenticates a later abort
retry against the removal record. Even when the retention end equals the
pin time, the retained charge lasts through stream clearance and verified `Removed`.

- **The number.** `request` is the first 16 bytes of SHA-256 over
  `"hirsel.place.request.v1"`, the Fleet public key, the node, the group name (u32
  length, then bytes), the group incarnation and an attempt (u32). `place` is the first
  8 bytes, little-endian, of SHA-256 over `"hirsel.place.number.v1"` and `request`. Both
  are `platform/operator.hirsel`'s `place_request` and `place_number`. The want does not
  carry the attempt; the controller searches attempts `0..PLACE_ATTEMPT_SPAN` (1,024).
- **Dropped, with no answer and no write.** A want whose `node` or `incarnation` is not
  the link's; a request not 16 bytes, a `place` of 0 or other than `place_number(request)`;
  a request no attempt makes for the node, group and group incarnation; a `scope` that is not the
  identity of its group and group incarnation; a nonempty `hub`; a stream root that is not its own
  `stream_root_dir`; a signature that does not verify under the node's catalog key.
- **The decision reads rows only**, in this order: a `removals` row for `place` is
  `Taken`; a Place row whose `fleet.host_requested[place]` is this node and request is a
  repeat; any other Place row is `Taken`; a birth that is unknown, retired, recorded for
  another room, or seated at another number that has no `removals` row is `Taken`; a node that is not a `Serving` member at the
  want's incarnation is `NotServing`; a Fleet bucket that keeps no versions is
  `Unprotected`; a node whose `fleet.host_request_counts` has reached
  `fleet.place.host_max` is `HostPlaces(fleet.place.host_max)`, and one whose
  `fleet.host_retained_counts` has reached `fleet.place.host_retained_max` is
  `RetainedPlaces(fleet.place.host_retained_max)`. These two counts include a Place that
  sleeps; `host.places.running` on the host does not. A node that lacks another resource is
  `Full`. A refusal is `PlaceRefusal { request, why,
  signature }`, signed by the Fleet key, and records nothing, so a want refused for
  room is issued once the limit allows it. A repeat sends the grant and the Order again while
  the delivery is unanswered, and nothing once the host has answered.
- **Issued, in one transaction.** The registry record's Place number, checked again as
  live; the Place row and the delivery of its Order to the
  node at the want's incarnation, at generation 1 (or one above an Order a freed
  operator Place left at that number); `host_requested[place] = (node, request)`;
  `host_request_counts[node] + 1`, read in the transaction; and the Place's stream
  grant at the Order's generation, written by the same body a polled grant runs.
- **Answered only after the turn is durable.** Wants and operator Placements of one
  controller turn commit one transaction each, wait once for durability, are published
  in commit order, and only then answered. The host receives `StreamGranted`, then
  `Assign`; the delivery pump resends the Order until the host answers.
- **The count falls at the pin.** Starting a removal, a refused Order's included, leaves
  `host_request_counts[node]` unchanged. The transaction that pins the removal's
  verified terminal head lowers it and raises `host_retained_counts[node]`; the one that
  records `Removed` lowers that (a removal recorded `Removed` with no pin lowers
  `host_request_counts[node]` there). The `host_requested` row is kept. A host cannot
  free a slot by refusing its Orders before a terminal head is pinned, and a host that
  creates and removes Places inside a retention window is bounded by the second cap.
  A prompt removal (its end at its pin) sits in the retained count for its sweep.
- **A refused Order removes the Place.** When the host finally refuses the Order of a
  host-requested Place (`order_refusal_final`), the controller starts that Place's
  removal instead of freeing it (see "Removing a Place"). The number stays `Taken`.

An enrolled catalog key can therefore create, on its own node only, up to
`fleet.place.host_max` Places whose removal is not pinned, and hold up to
`fleet.place.host_retained_max` more pinned and not yet `Removed`, each a fresh prefix at a number the
controller recomputes. It cannot name another node, another group's Place, or a number
already issued or removed.

### Reader regions

The host operator sets an optional case-sensitive `host.fleet.region` in
`host_v1.Host` or with `--set`. It occupies 1 to 128 UTF-8 bytes in the Fleet report.
The launcher reserves `-` for no label. The Catalog pins the label at enrollment
and reports it in `NodeAnswer` across restarts. A conflicting startup setting
refuses the open. Fleet reads this label from the current incarnation's authenticated
`MoveReport`. The label grants no authority and is independent of the Bucket's AWS region.

### Reader assignments

The operator sets a group's optional `readers` policy with
`SetReadersAsk(group, policy)` on its Catalog. The group includes its incarnation.
Omitting the policy clears it. A Catalog row without the field defaults to `None`.
A nonempty policy requires a known holder memory limit. The current seat advertises
that limit, the policy, Place and assignment generation in the registration inventory.

For each fresh node sample the controller considers settled Places in Place order.
It verifies the incumbent node, incarnation and winning generation and skips the
holder's own node. `Regions` requires an exact label match. `Everywhere` includes
unlabeled nodes. Each reader costs the holder's full limit from the target's
capacity after resident allocations and earlier readers. An unfunded Place is skipped.

A signed plan replaces the target incarnation's complete reader set. The signature
covers the target, its monotonic sample and all assignments under a distinct Fleet
context. A continuing assignment keeps its generation. Policy removal, drain and
memory pressure withdraw the reader on a new sample. The Catalog rejects replays,
checks local capacity again and expires a lost plan after six seconds on the
target's clock. `ReadersAsk` returns the current set. These are desired generations
only. They carry no Store claim, fence, reservation or move permit.

The Platform Front API takes an explicit holder or reader role for a connected
stream. A reader publishes routes after catch-up and receives peer `Advanced`
hints as Front `Hint` frames. Closing its stream removes only its registration.
Supervised ingress still attaches holders only. A plan alone does not start a
reader process.

### The bucket's coordinates are pinned at enrollment

The bucket's coordinates are public and have one source, the Fleet.

- **The join seed** holds the controller's roster row, the Fleet's assignment public key
  and the bucket coordinates the controller runs with (`fleet.bucket.endpoint`,
  `fleet.bucket.aws_region`, `fleet.bucket.name`, `fleet.bucket.prefix`).
- **The host catalog** records the controller-allocated node and the public seed in
  `platform.node` for the life of the catalog. The same node and seed is idempotent.
  A conflicting enrollment is denied.
- **A host sets no coordinate.** The host settings are `host.fleet.listen` (the link
  endpoint's IP:PORT), and the bucket credential `host.bucket.cred`, a BB-6
  Cred source ([TLS-7](tls.md#tls-7-credential-grants)). For an enrolled or
  joined host, `host.fleet.listen` is derived from the pinned enrollment (a conflicting
  explicit value is refused). `host.bucket.cred` has no default, and its only value is
  `sealed:fleet_bucket`. `hirsel host run --joined` sets it, because the enrollment holds
  that key. Host startup refuses any other value and names the setting.
  host-run opens the sealed value when it starts the publish helper. A key it cannot open
  refuses that deploy `CodeMissing`, and no release is recorded.

Rejected: `host.bucket.endpoint`, `.name` and `.prefix` as host settings mirroring
`fleet.bucket.*`. A host whose prefix differed from the controller's would open a Store
the controller never reads, and every move would end `NoHead` with nothing naming the
cause.

### The seat

A **seat** is what the host gives a group's serving launch in place of a Store of the
host's own: the `s3.Bucket` of the group's Place, which is the enrolled
coordinates with prefix `<prefix>place/<P>/`, the rights to use it, and the group's claim.

- **Who has one.** An enrolled host gives a seat to every group whose
  `platform.assignments` row names a Place.
  On an enrolled bucket host, registration records the group and its image without opening
  its Store, and the first accepted Fleet order starts its first serving launch. A
  registered Place's first order is the answer to its own request (see "A Place asks for
  its number"). Accepting it is the seat transaction: it seats the Place and starts nothing. The
  first serving launch is then the Place's ordinary wake as a seated group, a genesis at
  activation 0 on the empty prefix.
- **What the launch carries.** The catalog host composes the Bucket value and sends it
  on `Launch.seat` for every Store-opening launch of a seated group (serving, every
  `InstallKind` and Store control), beside `Launch.place: Some((P, I))` and the launch's
  claim (launch.md "The move envelope", "Place directories"). Every launch of a seated
  Place works in `STATE/places/<P>/<I>/`, which holds cache and scratch only while the
  bucket prefix `place/<P>/` is the authority. The launcher adds the seat's rights to the
  child's set-3 rights descriptor in every mode that carries a seat, in the shape that
  carries the edge KEK to `certs@1` ([CERT-9](certs.md#cert-9-the-host-starts-certs1)).
  For a **Standalone** seat or a non-streamed Store-opening mode (`Install`, Store
  control), set 3 carries the bucket coordinates, the bucket credentials read from the
  host's credential source before the run starts, and one `Net` right that resolves the
  endpoint's host name, connects to it on its port and trusts the system roots for that
  name. For a **streamed** serving seat, set 3 carries only the bucket coordinates — **no
  bucket credential, no `Net` and no bucket resolver** — and its
  [journal slot right](launch.md#journal-slot-right) carries the third object-link
  descriptor to the host's journal helper; an old right that still carries a bucket
  credential or `Net` alongside a journal slot is refused. The deploy preview shows the
  credential's source and policy, never its value. The launch carries no other bucket
  right, and a launch with no seat carries none.
- **Only the runner takes it.** The group's `configure` returns `runner.seat(tuning)`,
  where `tuning` is the fields of a Bucket backing that are the group's to choose
  (`lanes`, `level`, `op_ms`, `cache`). `runner.operate` takes the seat's rights from the
  launch (coordinates, credentials and `Net` on a Standalone seat; coordinates and the
  three-descriptor journal slot right on a streamed seat) and builds the backing from them
  and the tuning. They are not parameters of the group's entry, and no value the group's
  code holds names them: `runner.Backing` is opaque. A group's code therefore cannot sign
  a request for its own prefix or any other Place's; a streamed seat never holds the
  bucket credential or `Net` at all.
- **The claim.** The seat's claim is the launch's move envelope, taken from it and from
  nothing else (RUNNER-SPEC §14.6): the Fleet's `Permit` while `GroupRow.moved` holds
  one, the group's `Continue` afterwards, and own-claim recovery as FLT-2 gives it. A
  seated launch with an empty envelope is a group's first deploy, and it creates the
  Store at the prefix by the head's `If-None-Match: *` write.
- **Refusals.** In a seated launch, a `configure` that returns any other backing ends the
  child `Seated` before any Store is opened. In a launch with no seat, `runner.seat` ends
  it `NoSeat`. A host that holds no credential source refuses the order `NoCredentials`
  in the catalog transaction and consumes no generation, so the controller places the
  group elsewhere.
- **Rotation.** Each serving launch receives the current generation of the host-sealed
  credential. Its expiration still applies to that launch (TLS-7).

Rejected: the seat's `Secret` and `Net` as grants of the group's own entry (the group's
code would hold a credential for every Place of the Fleet, and confining it would need a
credential per Place from the operator's identity service); coordinates or credentials in
the group's own configuration (ambient to the group, and the host could not move it);
credentials carried by a Fleet order (FLT-9: Fleet never carries a secret).

### The seat's journal slot

A Fleet host with a Bucket seat and `host.journal = Streamed(plan)` runs one journal
helper for the host. The catalog host starts it through the launcher with the enrolled
bucket coordinates and the host's stream plan. The launcher grants it the bucket
credentials and endpoint access, clock and randomness. The helper owns the
`store.JournalService` for that plan's host stream ID and deployment-wide stream root.
The stream root must be disjoint from the Place prefixes (STORE-SPEC §12.11.1).
`Standalone` seats use the ordinary Bucket journal and receive no slot.

A Fleet bucket host seats registered Places only while it runs its stream: each is a
streamed seat, and its Place request names the host's stream. A root may still be seated
`Standalone`.

The operator supplies `host.journal.op_ms` (a positive operation deadline in
milliseconds) and `host.journal.lanes` (the object client's requested lane count
and bytes per lane) at helper start. Both are required for a streamed Fleet host.
The helper uses these lanes and deadline for its service client and passes the
same deadline to `store.stream_service_bytes(plan, op_ms)` and the service's
`store.object_authority`. Its service authority uses the level name `"bucket"`.
The plan's `pool` ([`host.journal.pool.lanes` and `host.journal.pool.reserve`](../operator-settings.md#host-journal-pool-lanes))
sizes a second client at the same bytes per lane, the lane pool, which the helper starts
with `pool.lanes` lanes and hands to the service beside its own client. Each seat's
object link rides the pool's lanes, and a link's lane frees when the link ends.
Before any seat opens, the host funds the client and the service reservation and
Store validates the plan, including `hold_ms / 4 >= op_ms`. Missing settings,
an invalid plan or insufficient room refuse startup. A streamed seat holds no S3 client
of its own: its object requests ride the third descriptor (the object link) of its
[journal slot right](launch.md#journal-slot-right) to the helper's lanes (`F_open` stays
3 because the direct lane socket goes), while the child's head task still composes every
request and receives every reply.

For each streamed serving launch, the catalog host names the child's identity
(group, incarnation, generation and role) and the Place's exact enrolled prefix.
The helper takes one ordinary `store.journal_slot` for that launch. The child receives
one three-descriptor [journal slot right](launch.md#journal-slot-right) (data, control
and object link, in order) on its seat, and its set-3 right carries no bucket credential
or `Net`. Repeating a start of
the same live child consumes no second slot. A failed transfer or launch returns the
unused slot. A helper admission refusal, including `Full(Slots(c))` or `Full(Pins(c))`,
refuses the streamed start before the child opens the Store. A host's stream has slots
for `host.places.running` awake Places and one more for the janitor. A Place that goes idle frees its slot.

`runner.operate` consumes the right when it opens the seat's backing with
`store.streamed`. The open presents the seat's move envelope, including the empty
envelope at genesis. The serving child owns the Place head. The helper batches its
frames with those of the other Places on this host. The child's attachment binds the
StoreId and epoch to this slot at its assigned prefix. Its reports and the helper's
answers apply only to that attachment. Only Store's batch and register decisions can
acknowledge a commit (STORE-SPEC §12.11.4).

**After the child ends.** A force-end, or the end of a child after lease lapse, closes
its connection and frees the ordinary slot. A batch that the Place head still names
remains pinned. The helper drains `journal_janitor_asks` at the stream's idle poll
and presents the ask's prefix, StoreId and observed head pair to the catalog host on
their private control connection. A lease timer alone cannot authorize an open.
The host derives the prefix from the enrolled bucket and the signed assignment's
Place number. It requires exact equality with the ask's prefix and checks the ask's
StoreId against the group's recorded StoreId. It admits cleanup only after confirming
that the group has no live or starting child and that `platform.janitor_attempt`
returns the row's attempt for that pair. The host serializes the janitor open
with starts of that group until the helper finishes or ends. Its answer on that
connection binds the group incarnation and Place
to this ask and attempt for one close. A child slot has no operation to request
cleanup. After a catalog restart the host reconciles the launcher's child inventory
and any outstanding helper operation before admitting either. Other groups can
still start.

A package dev start can span two children. When the current serving probe
reports `PlaceCurrent` for the member's Store, the Catalog keeps cleanup out
while the launcher selects a reopen or predecessor install. This reservation
ends when the follow-up starts or is refused permanently, the Catalog session
ends, or `host.operator.admission_ms` elapses on the monotonic clock. The
reply grants no claim authority. Both launches use the group's recorded claim.

**The janitor opening.** The helper builds a fresh object client at that Place
prefix from the enrolled endpoint, region and bucket, its launcher-granted endpoint
`Net` and the host's configured credential (including refresh for a `Cred`).
It uses `host.journal.lanes`, `host.journal.op_ms` and no object cache. For the
Place authority it uses the single objects@1 level name in the head's `AUTHORITY`
frame. Store makes that name available with either kind of janitor ask from the
same head read that supplied the StoreId and pair. It checks the objects@1
declaration, bucket and prefix before using the name. This preserves a group's
chosen durability level across helper restarts and leaves its cache directory in
the serving child.

The helper calls `store.janitor_close` with that authority, the admitted attempt
and a Bucket writer opening. Its kind uses the same host lanes as the client.
`host.journal.janitor_share` is the required Store opening share in bytes for a
streamed Fleet host. The host charges each close to its Place budget, including
the object-client lanes under Store's ordinary Bucket accounting. The reserved
slot and pin are already charged to the service. The opening uses
`store.default_settings()` with `create = Some(false)`. Leaving the genesis
limits and stream quota unset adopts the Store's recorded values. Activation and
release binding are unset for a close, which runs no release and installs none.
An unfunded open leaves the pin for a later poll.

Store rechecks the cause, uses its **reserved** slot, expects the ask's
StoreId and claims with `Continue(expect = observed pair, attempt = row attempt)`.
A cause already gone gives `JanitorCleaned` with zero writes. A moved head gives
`Superseded` with zero writes, and another Store at the prefix gives `Foreign`.
On a win, close settles the Place and the service releases the pin under §12.11.8.
The janitor writes no catalog claim. On the next serving start the host adopts the
winning head under FLT-2, then relaunches. An ineligible ask can recur while its
cause lasts.

If the helper dies, its connections close. Outstanding tickets follow Store's
undecided-outcome rules. The catalog host restarts the helper on the same stream ID
and root. Store elects a new incarnation and rebuilds pins from the durable index and
batches before advancing collection (§12.11.7–8). A batch after the last index
can identify a pinned Store without its prefix. For such a pin the helper requests
the prefix by StoreId from the catalog host, which derives it from the recorded
StoreId and assignment. An unresolved pin stays pinned. Once the old incarnation
is fenced, a straggler whose head still names that incarnation of the same stream
is eligible under §12.11.8. Its claim follows the no-hold rule of §12.11.7. A
different live stream remains that stream's responsibility. The new helper polls
the head again and obtains fresh catalog admission before opening. A new launch
needs a fresh slot.

**Owed work.** At each idle poll the helper reads `store.journal_owed` (STORE-SPEC
§12.11.8 "Owed work") and, when the list differs from the last one it sent on this
connection, sends it to the catalog host as the journal ask `Owed(entries, last)`: the
list in parts that each fit one journal frame, `last` set on the final part. The first
send on a connection is the first non-empty list, and a list that empties is sent empty.
The host replaces its copy of the stream's list when a final part arrives, dates each
duty on its monotonic clock when it first holds it (a changed cause keeps the age), and
answers it as `Node.stream_owed` in `hirsel host show` (cli.md). A new helper connection
clears the host's copy; the restarted helper reports again at its first poll. The list
is advisory: it changes no admission, no health and no readiness.

**Recovering before slot admission.** The helper includes the verified head's
`ORIGIN` with its observed StoreId and pair. Under the same exclusion used for a
close, the catalog first checks the signed assignment, exact prefix, group
incarnation and StoreId. If the pair differs, it applies the FLT-2 own-claim
transaction to that observation. The transaction rechecks the group's current
claim, including its class and attempt, and records the new pair with a fresh
attempt. A mismatch leaves the row alone. Only after a durable adoption may
`janitor_attempt` supply the matching Continue. This recovery requires no
ordinary slot. A direct-service head with no live tail and a sealed range that
still pins this stream qualifies for the same check. A live tail on another
stream does not.

**The first attachment.** Before allowing a streamed genesis to publish a head,
the catalog binds a fresh prospective StoreId to the signed Place assignment
in its catalog. Every retry of this genesis uses that ID, a fresh holder and
an absent-only head write. Until it has a recorded pair the catalog may recover
only an epoch-one head at the exact assigned prefix with that ID and no ORIGIN.
If a serving launch finds this head before any batch exists to rebuild a pin,
the catalog records the verified pair with a fresh Continue attempt and refuses
that launch. Its retry carries the new attempt. An absent head
permits another genesis with the same ID. A different ID or a non-genesis head
without a matching row claim refuses recovery. This binding permits prefix
lookup even when a genesis CLAIM batch outlives the first child's PlaceOpened.

| Last step before the process ends | Recovery |
| --- | --- |
| The catalog has authorized a launch. The helper has reserved or granted a slot, or the launcher has transferred one or both descriptors. | The launcher reconciles by the complete child identity. It reuses the live launch. Otherwise it closes outstanding endpoints and waits for the child's end before retrying with a fresh pair. The helper frees an unused reservation on connection loss. |
| A child or the helper has acquired a hold or written immutable objects, before the head CAS. | Store rereads the head. The existing claim still applies if the CAS missed. Store resolves outstanding holds by its register rules. An object write alone grants no claim. |
| A child's genesis or later head CAS won before the catalog recorded PlaceOpened. | Reconcile the child first. Recover a missing genesis pair from the prospective ID as above, or adopt the verified ORIGIN under FLT-2. A buffered PlaceOpened for an older child cannot overwrite an adopted pair. |
| A batch reached the bucket before the child received its acknowledgement. | Recover the batch under Store's undecided-outcome rules. After election, resolve its StoreId against the catalog and read the head before collecting it. |
| The helper's Continue won before settle, including loss of its CAS reply. | Rebuild the pin, read the current head and recover its own claim before ordinary admission. A fresh ask can close under the new row attempt on the reserved slot. |
| The catalog ended during adoption, or after the row commit but before the helper received the attempt. | Reconcile existing children and terminate or drain the prior helper operation. Re-read the row. A committed pair already has its attempt. An uncommitted adoption is still eligible under the old claim. |
| A settle wrote objects, published its head, or released the in-memory pin before a checkpoint. | Only a verified head excluding the batch permits release. If the head still names the batch, retry on the reserved slot. Otherwise a poll or election rebuild clears the pin without another claim. Store resumes index publication, register advancement and retirement in their usual order. |

**Fork links.** A fork's point reader and Bucket founder reach the bucket through
the same helper, on `journal_fork_links` (STORE-SPEC §12.11.12). The sequence is:
1. The Catalog dispatches `ReadForkPoint`, `FoundBucketFork` or `FoundCutFork`.
2. The launcher answers `ForkLinkOffered(transfer, attempt, generation, place, closure)`.
   It makes one socket pair per link (`place`, plus `code` for a read or plan), passes the
   helper ends under a fresh transfer number on the descriptor-transfer channel and holds
   the worker ends and the job. `place` is the source for a read, 0 for a plan and the
   reserved child for a found; `closure` is the assembly's code object names, empty for a
   found.
3. The helper asks `Next`. The Catalog answers `ServeFork(transfer, terms)` with the role
   and its names in parts of at most one frame each, acknowledged by `ForkPart`.
   For `CutPlan`, every part carries the same pool root and cut-generation root. The
   Catalog derives the latter from its Fleet seed, custody tag, cut key and signed
   generation. It supplies the staged names from the signed `Opened` reply. The helper
   checks the exact directory layout and its own custody tag before serving either link (C2).
4. The helper answers `ForkServed` or `ForkUnserved(reason)`.
5. The Catalog sends `ForkLinkDecision(transfer, attempt, generation, refusal)`. `None`
   starts the worker with the coordinates and its links alone; any other decision closes
   every pair of the transfer and answers the dispatch empty.

The helper takes the Place number and the founder's keys only from `ServeFork`, derives
every root from its enrolled home prefix, refuses a root over the stream root or (for a
founder) over a live slot's Place, and refuses non-canonical names. The Catalog checks
every term from durable rows before `ServeFork`: the reader's Fleet-signed holder on this
node, the pinned plan, and for a found the signed hold and the charged keys. A failed check
serves nothing and ends the fork `Denied`. One fork transfer runs per host, with at most
`FORK_LINKS` = 2 links, on ordinary lanes of a pool of `max_slots + 1 + FORK_LINKS`
links; admission is all or nothing. A link ends at its socket's EOF, at helper arrival plus
`FORK_LINK_MS` = 900,000 ms (never extended), when the Catalog connection closes or when
the helper restarts. Refusals: `Malformed`, `Overlap` and `Live` are terminal `Denied`;
`Missing` (the transfer was lost) and `Pool` are retried by the next dispatch; `TooLarge`
is `Unsupported`. A host without checkpoint custody, a dispatch for another custody
tenant, and a driver under tape (`HIRSEL_RECORD`, `HIRSEL_RECORD_ID` or `HIRSEL_REPLAY`)
answer the dispatch with its digest alone (terminal `Unsupported`) before any offer, so no
fork link exists under tape. A host with custody whose bucket or journal helper is not
there yet answers it empty, and the Catalog sends it again. A worker that receives
`Fatal(Malformed)` from its link maps it to terminal `Denied` and never retries.

A journal per child would lose cross-Place batching. Putting it under the Place prefix
also violates Store's disjoint-root rule. A bucket claim fences a head write but
cannot attest that a shared batch is safe to retire. Placing the service in the
launcher would give the launcher Store's batching, recovery and collection duties.

**Fleet law.** With room for one ordinary pin and the reserved janitor pin, start a
seated child through the launcher with a non-default durability level, its own
operation deadline and a directory-backed cache. Record its `PlaceOpened` and
acknowledge a write. Force-end the child and restart the helper before its first
cross-index write or janitor close. Observe the rebuilt pin and another ordinary
admission refused for pins. The restarted helper has only its host grants.
Run a second case that ends the replacement helper immediately after its Continue head
CAS and before settle. Recover the catalog pair without an ordinary admission.
Let the helper carry out the ask. Observe the pin clear, a new ordinary admission
succeed, and the restarted group serve the acknowledged value after own-claim recovery.

### A Place's first wake

On an enrolled bucket host a registered Place gets its number by asking the controller when
it first wakes. No operator places it.

| State | Catalog holds |
|---|---|
| **Unseated** | group row, no Store, no assignment row, no request row |
| **Asking** | the above and a `place_requests` row |
| **Seated, unborn** | an assignment row for Place P; the request row is gone |
| **Seated** | the assignment row and the Store pair from the first open |

An ensured Place starts Unseated: its group row has an empty Store location and no
directory is made. Only a wake cause leaves Unseated, and no state leads back to it.
Removal ends a Place in any state.

**The request and the number.** The request for a Place's attempt `a` is
`SHA-256("hirsel.place.request.v1" ‖ fleet_key[32] ‖ le64(node) ‖ le32(len(group)) ‖ group
‖ le64(group_incarnation) ‖ le32(a))[0..16]`, and its Place number is
`le64(SHA-256("hirsel.place.number.v1" ‖ request)[0..8])`. `fleet_key` is the Fleet key
pinned at enrollment and `group` is the birth and `group_incarnation` the
namespace generation. Both functions are
`operator.place_request` and `operator.place_number`. An attempt whose number is 0 is
skipped. The attempt rises only when its number is spent: when the controller answers
`Taken`, or when this host finally refuses the order for it. At 1,024 attempts the request
is spent for good. Every later wake of that birth is then refused
`Denied` and says to remove the Place and ensure its key again.

**What the Catalog stores.** `platform.place_requests` maps a group to
`{ group_incarnation, attempt, request, place, state }`, where `state` is `Asking(seq)`,
`Refused(why)`, `Declined` (this host refused the order) or `Spent`.
`platform.fleet_due` is the Catalog's ordered queue to the controller: a sequence from the
cell `platform.fleet_due_next`, mapped to `WantPlace(group)`, `Register(group)` or
`WantStream(place)`. A `WantPlace` entry exists exactly while its row is `Asking`. A
`Register` entry lasts until the controller acknowledges the row. A `WantStream` entry is
appended when a serving start or journal offer finds no stream grant for the Place's
current stream entry, and deleted when a matching grant is recorded. `platform.assignment_places` maps a Place number to
its group, the inverse of `platform.assignments`. A request row exists only while the Place
has asked and is not seated. The transaction that seats or removes the Place deletes it and
its due entry.

**The wake.** A wake cause of an Unseated Place runs the usual checks (retiring,
cut, a live control, run or install and a failing start), and then, in
place of a launch, one Catalog transaction. That transaction first refuses what accepting
the order would refuse: no bucket credential in the policy is `NoCredentials`, and a
standalone Bucket row is `Denied`. With no row, or a row for an earlier group incarnation,
it writes attempt 0 as `Asking` with a new due entry. A `Refused` or `Declined` row becomes
`Asking` with a new due entry. An `Asking` row is left as it is. The wake sends no launch
and leaves the Place's wake row Clean. The Front is answered `Waking` while the Place's
request is `Asking`.

**The link.** The link helper asks the host for its due rows on the Fleet link listener.
`PlaceNeedAsk(after)` answers the first due want above `after`, built from the current rows
with the host's current stream (root, high and low ID) and signed with the catalog
attestation key. While the host has no stream plan it answers `None`, and the want stays
due. The helper sends each want to the controller as `PlaceAsk` and keeps up to 64 wants in
flight. It asks again with the highest sequence in flight, refills as answers arrive and
re-sends an unanswered want. `PlaceRefusedAsk(refusal)` hands the host the controller's
signed refusal. `RegistrationDueAsk(after)` and `RegistrationDoneAsk(seq)` drain the
`Register` entries.

**The order.** An order for a registered Place that has no assignment row is accepted only when
the Place's request row is `Asking` for the group's incarnation and names the order's
Place, and the order carries no claim. Any other is refused `Denied("no Placement was
requested for this Place")`, which also refuses an operator Placement of a registered Place. A
matched order runs the seat transaction. It writes the Place's
genesis authority, the assignment row and `assignment_places`, deletes the request row and
its due entry, appends `Register(group)`, and starts nothing. After the commit the host
clears the Place's failing start and wakes it as due, so its first serving launch follows
as for any seated group. An order re-delivered after the seat is answered as any repeat at
the recorded generation and changes nothing.

**A refusal.** A refusal is counted only if it verifies under the Fleet key and its
request is the Place's `Asking` request. `Taken` spends the number: the next attempt is
taken, or the row is `Spent`. `Full`, `HostPlaces`, `RetainedPlaces`, `NotServing` and `Unprotected` keep the request.
Either way the due entry is deleted and the refusal counts as a failed start of the
Place, with the reason `Fleet refused a Place for NAME: WHY`, under the host's start
backoff. When the backoff passes the host asks again in place of a retried launch.

**This host refuses its own order.** When accepting an order fails with a final refusal
(every class but `Busy` and `Store`, `operator.order_refusal_final`), and the Place's
request is `Asking` for the order's Place and the Place has no assignment row, one
transaction raises the Place's genesis floor above the order's generation and spends the
number, recording the row as `Declined`. That transaction runs before the refusal is
answered. A later delivery of that order is `Stale`. The refusal counts as a failed start
(`this host refused the Order for NAME: ERROR`), and the retry asks for the next number.

**Removal.** Retiring an Unseated or Asking Place deletes its request row and due entry
with its group. A late order for it is refused `Retiring` or `Unknown`, which is final.
Retiring a seated Place appends `Register(group)`, so its withdrawal and retirement
signature reach the controller at once.

**A Place that holds a Directory Store.** Fleet refuses enrollment of a Catalog with an
opened user Store. If an enrolled Catalog holds a registered Place with a Directory Store
and neither an assignment nor a restored seat, the host refuses it at its wake with
`Denied` and says to remove the Place and ensure its key again. Nothing reads such a Store
into a seat.

**Cold Places, triple-quiescence eviction and the shared scheduler.** A cold Place in the
Catalog is its durable rows and nothing else: no volatile map entry, no timer and no queue
entry. A hot Place holds a volatile entry (`h.vol`); reading a cold group yields the
default built from its durable rows, and `NodeAsk` reports the hot count (`hot`). At the
end of each turn, a hot group is evicted when triple quiescence holds: no Place starting,
running or stopping and no queued wake or live deploy/backup/capture; no Placement request,
due registration, queued stream need or in-flight erase; and a `Clean` wake row with no
pending `Permit`, recovery or failing backoff. Background work not driven by an event
(the registration inventory pass, the bounded `StreamNeedAsk` scan and owed deletion
re-sends) runs through one shared scheduler bounded by
[`host.fleet.background`](../launch-settings.md#host-fleet-background) (1 to 64, default 1),
with one cursor per work kind. `StreamNeedAsk(after)` serves due `WantStream` entries first
without advancing `after`, and otherwise scans `platform.assignment_places` above `after`
for at most `STREAM_NEED_SCAN` (256) rows per ask, returning the cursor it reached (0 on
wrap).

### Removing a Place

Fleet removes every Bucket Place by installing a permanent `PlaceTombstone` at
its enrolled `place/<P>/head`. The Store record, its conditional write and its
readback are specified in [STORE-SPEC §12.3](../../core/programs/store/STORE-SPEC.md#123-claim-advance-and-the-head-poll).
A validated terminal head makes serving operations refuse with `PlaceRemoved`.
The removal consumes P permanently.

- **The request.** `hirsel fleet remove --place P --state DIR [--wait[=DURATION]]
  [--json]` submits `RemovePlace(P)` to the controller's administrative
  `fleet.sock`. The controller commits `Removing` in `fleet@1` at a generation
  above every assignment it has issued for P. It stops deploys, moves and
  serving permits for P and withdraws its route. Repeats return the recorded
  generation, phase and outstanding work. `--wait` returns at the pin with
  `Retained { until_ms: E }` when the Place's retention window ends after its pin
  (see "Clearing historical streams and sweeping"), and otherwise goes on to `Removed`.
  `--wait=erased` waits for the erase and returns `Removed`; its timeout result names E
  beside the outstanding work. A repeat, and the removal status, answer
  `Retained { until_ms }` while the row is retained. Removing a
  registered Place's number retires its birth in the transaction that records `Removing`
  (see "Retiring a registered Place"). The genesis assignment transaction
  retains each recipient, its incarnation and highest issued generation through
  refusals, redeploys and head binding. Only complete histories, recorded since
  catalog creation, can establish that a number never had a seat, assignment or
  Bucket publication authority. Fleet can retire such an unused number directly.
  An issued assignment with no observed genesis takes the tombstone path.
- **A refused Order of a host-requested Place.** A final refusal of the Order of a
  Place the host asked for starts that Place's removal, as `RemovePlace(P)` does, in
  place of freeing it; an operator-placed Place nothing touched is freed as before.
- **Who could hold a pin.** The controller owns a ledger in `fleet@1`, outside the
  Place and its stream roots. Before the catalog can give a seated writer or janitor
  access to a stream for P, it needs a controller-signed grant for P, the assigned
  node and incarnation, assignment generation, and exact stream root and
  `host_stream.Id`. The controller commits the grant before releasing it; a host-requested
  Place's first grant commits in the transaction that issues the Place. It
  checks the Place's complete grant history and refuses a different root or
  mixed historical roots. One inventory entry per (P, node, incarnation,
  root, stream ID) covers its grants.
  The controller authenticates the catalog's request and checks the current
  assignment. The host checks the grant against its actual plan before admission.
  This covers genesis, move attempts that never bind, restarts and replacement
  stream IDs. A claim that
  can write a hold on the predecessor's stream requires that stream to be in P's
  ledger as well. So a stream can have several entries: its owner's, the node whose
  helper runs it, and one for each node P moved to from there. A retry may reuse a matching grant. A different stream requires
  a new grant. No head, callback or successful launch is needed to record exposure.
  The controller retains the union through moves and checkpoints. The transaction
  that records `Removing` closes admission and freezes that union. A grant racing
  this commit is either in the frozen set or refused. Completeness starts with
  the first catalog declaration, before any grant. Missing provenance keeps final
  erase closed, even for an empty table or a Place that never moved.
- **The pool pin.** Each request offers a pool: empty, or the 16-byte tag of the
  helper's custody when the Place's tenant is that custody's. The
  first committed grant pins the Place to its offer, on the Place row, once. A later
  request is granted only when the pin is empty or equals its offer, and every grant
  carries and signs the pin, never the offer. A fork child's pin is its held
  reservation's pool. A removal row keeps the pin.
- **The catalog floor.** The owning catalog durably rejects stale assignments
  for P, including on restart or group re-creation. A signed floor update lets
  it suppress stale launches. Fleet can install the tombstone while any genesis
  recipient is serving, offline or has a PUT in flight. It collects no
  `FenceReceipt` as evidence for erasure. Roster eviction withdraws membership.
  After external Bucket credential revocation the administrator may record
  `ConfirmBucketRevoked(node)` through the local owner's socket against the
  durable `Revoked` revision. These records govern node access and the
  stream-retirement alternative below. Neither recalls an admitted PUT.

#### Designating the eraser

The controller prefers the holder, then any connected Serving catalog enrolled
for the pinned Bucket with a bound catalog attestation key, seat rights and
the installed erase helper. Selection is by P and removal claim. It requires
no local group row or serving slot. The controller persists the
designation in `fleet@1` before dispatch. Its domain-separated signed order
binds the Fleet, Bucket and exact prefix, P, removal generation, designation
sequence, step, claim (Store binding, expected predecessor and Permit attempt),
node and current incarnation. Fleet advances the sequence on reassignment.
The controller's own host has no link to itself: the controller counts it as connected
when it can ask its own catalog, names that catalog's incarnation in the order, and gives
it the order over that catalog's operator socket.
The controller repeats the order until the erase is done. The first repeat follows after
50 ms, and each later wait is twice the one before, up to 5 seconds. Only progress of the
removal starts the waits over; a Bucket answer that changes nothing does not.

The catalog verifies the signed order and its own enrollment and incarnation
before recording a per-Place job. The order authorizes only that job. It
cannot retire a group by name, even if a group with that name exists locally.
The owning catalog retires the matching ordinary group incarnation with local
disposal `Keep` and advances its generation floor. A host-local disposal of a seat can discard its cache and
local rows. Only Fleet authorizes removal of its Bucket Store.

The catalog sends `EraseSeat` with that job's identity, seat and claim to the
launcher. When the launcher reports the erase's `FinishErase` step complete, the
transaction that records it also deletes the group's assignment row and the
Place's inverse row when they still name the Place, and owes the drop of the
seat's directory `STATE/places/<P>/<I>/` (launch.md "Place directories"); the
directory goes with the Place's tombstone. The launcher has host-run start the installed
`libexec/hirsel/store_erase`, which reads the seat and claim from its input and holds the
bucket writer right (set 7 in launch.md). No App, member or `fleet_link` gets that
right from an erase. A host runs two erases at once and the rest wait in order, apart from
serving orders. The same order again while its erase waits or runs starts nothing. After a
restart the controller's repeated order starts it again, and the claim makes that safe. The
Fleet link relays signed orders and replies.
Only the catalog or launcher holds the enrolled catalog signing key, outside
`STATE/fleet` and directories the link can read.

#### Installing the terminal head

The transaction that records the erase order of a Place with a pinned Store signs one
`Retirement { fleet, scope, binding, store_id, removal_generation, final_revision,
final_days, signed_at_ms }` with the Fleet assignment key and stores it in the removal
row. `binding` and `store_id` are the pinned Store's; `final_revision` and `final_days`
are the scope's newest horizon revision and its days, absent when the scope has none.
Every Install order for the Place carries it, byte-equal, to every eraser. The eraser
writes Store's retirement receipt `retired-<epoch>-<holder>` before the terminal CAS
(STORE-SPEC §12.3). A Place with no pinned Store has nothing to retire and gets none.

1. For a bound Store, verify the namespace, pinned StoreId and predecessor
   against the removal Permit. Recover the serving head under the Store claim
   rules and PUT the terminal candidate with `If-Match` on its final read tag.
   For a head attached to a host stream, the eraser also reads that stream under the
   Fleet prefix's `streams/` and settles its tail first.
   The tombstone itself contains the detached successor pair, the Permit
   `ORIGIN` and the MUST `TOMBSTONE` frame (`0x00A1`). It has no ATTACH or
   references to Store data. This CAS deposes the writer before any delete.
2. For an authorized unbound removal, a definite 404 permits a conditional
   tombstone create with `If-None-Match: *`. Use the grant's namespace and
   Store's unfounded identity at epoch 1. If genesis wins, verify its Store,
   obtain a Permit for its actual StoreId and pair, and take step 1. A 404 for
   a pinned Store leaves the order pending.
3. On conflict read the head. Concurrent erasers can propose different holders,
   but only one conditional write wins. All retries recover that winner only for
   the same authority, Store binding and removal Permit ORIGIN. Once Fleet has
   pinned the terminal pair, every subsequent read must match it too. A serving
   advance under the expected pair requires recovery and a fresh tag. A different
   serving claim requires a new Permit. A foreign tombstone stays untouched.
   On uncertain delivery retry the identical bytes and precondition within the
   Store budget. Exhaustion leaves the job pending.

The controller independently verifies and pins the terminal record for P and
its removal generation. When the order carried a `Retirement`, it also GETs the
receipt at the name the tombstone's pair gives and verifies it with Store's receipt
view: its header, its `Retirement` byte-equal to the removal row's, and its head the
tombstone's predecessor. A tombstone with no valid receipt at that name pins nothing and
the removal stays pending. Its detached ORIGIN identifies the winning removal
across a lost reply and gives stream holders a permanent witness for clearing
pins. A separate intermediate head and a final head DELETE have no role.

#### Clearing historical streams and sweeping

**The pin and the window.** The pin's R (`retired_at_ms`) is Fleet time at the pin; with
Fleet time unavailable the pin waits for a later pass. Store's end is computed from the
receipt's bytes and R (STORE-SPEC §12.3 "The end"). Fleet's end is computed over the
scope's `horizon_revisions` with commit time C at or before R: R plus the newest one's
days, and for each earlier revision, the lesser of the next revision's C and R plus its
days, a day being 86,400,000 ms. E is the greater, computed once at the pin; with no
receipt, or no revision and no record, E is R. One transaction moves the removal row to
`Retained { pair, receipt_digest, receipt_len, retired_at_ms, end_ms }`, writes the due
entry `removal_due[(E, P)]`, moves the host counts (see "A Place asks for its
number") and answers waiting removes. A retained Place is cold: the controller keeps no
memory for it beyond its scheduler's `RetainedDue` cursor, the cold-head sweep skips it,
and nothing under `place/<P>/` is requested before E. Each `RetainedDue` step reads due
entries at or below Fleet time in key order, and for each signs `HorizonTime { retired:
true, time_ms }` at or past E for the scope's newest revision and, in one transaction,
records the `FinishErase` designation (the pair, the receipt's name, digest and length,
R, E and that proof), creates the janitor entry and deletes the due entry. The eraser is
chosen then, from the nodes enrolled at E; the tombstone's installer need not exist.
With Fleet time unavailable at E the entry stays for the next pass.

The first destructive sweep requires final Fleet authority and proof for every
frozen stream entry. Once Fleet time is at or past E, the controller sends each
unproven entry's node a signed clearance request naming the exact prefix, StoreId,
stream and terminal pair and ORIGIN, and repeats it until the entry is proven. It
sends nothing before E. For an entry on its own node it asks that node's catalog
directly. A proven empty inventory satisfies this step immediately at any move count.

Only a stream's owner can clear it. Every other node with an entry for the stream closes
instead: its catalog makes P's floor durable, after which it admits P to no stream, and
signs a `StreamClosing` binding Fleet, the entry and the removal generation. It answers so
for every stream that is not its helper's own. A node without a running helper does not
know its own stream yet, so it answers that the entry waits.

- **The clear that counts.** A clearance request carries `after`, a digest of every closing
  the controller has recorded from the stream's other nodes for this removal, or nothing
  without any. A receipt proves the owner's entry while its `after` is the current one.
  Each new closing changes the digest, so the controller asks the owner again, and the
  owner clears again. The owner's catalog gives no receipt for a clear that its helper
  began under an earlier request.
- **An entry of another node** is proven by that node's closing together with the owner's
  receipt that counts. The receipt's clear began after the closing, so it removed every
  hold the node could have left in the stream, and no later one can follow.
- **No waiting in a circle.** A closing needs no clear. After a move there and back each
  node owns one stream and has an entry for the other's: both close, then both clear.

While the owner is away, its own entry and the entries of the other nodes for its stream
stay outstanding, and the removal waits for its return.

The first repeat follows after 50 ms, and each later wait is twice the one before, up to
30 seconds. A new connection to the node starts its waits over, so a holder that returns
is asked at once. A helper that starts on a node that stayed connected can wait out the
current delay. Each pass asks a bounded number of entries and the next pass continues
after them, so a removal that cannot clear does not hold back the others.

After a request that the controller's own catalog leaves unanswered, the controller sends
that catalog no further clearance or non-use request for at least as long as it waited,
in this pass or a later one. The wait grows as above and ends early once the catalog
answers any of the controller's stream requests again.

The requests resume after a controller restart with no new command, but not at once: a
restarted controller has no Fleet time until its clock passes the `reserved_ms` its
predecessor saved ("Fleet time"), so a removal already past E waits up to
[`fleet.horizon.time_reserve_ms`](../operator-settings.md#fleet-horizon-time-reserve-ms),
10 seconds by default, before its next request.

- For clearance, the catalog floors admission for P across restart. The Store
  helper fences outstanding writes, checks the terminal head, clears register
  rows and durably checkpoints the remaining pins under STORE-SPEC §12.11.8.
  Other Places can still pin the same batch. The enrolled catalog signs a
  `StreamClearReceipt` binding Fleet, P, StoreId, grant node and incarnation,
  stream root and ID, removal generation, terminal pair and ORIGIN attempt,
  and the stream incarnation and committed register revision. A rebooted
  catalog can answer for its earlier grant after its helper clears that stream.
- A retired stream has no proof yet: Fleet neither requests nor accepts one, and the
  entry stays outstanding. The proof to build requires its permanent withdrawal from
  admission, the node's roster revocation and the matching local confirmation of external
  credential revocation. An enrolled recovery catalog must attest its helper's
  Collecting election, terminal batch fence, empty register rows and advance of
  `low` past every fenced incarnation's last data batch. Record the signer and
  committed revision against the exact entry and removal. Eviction alone cannot
  release a shared pin.
- For unfounded genesis with a stream grant, the catalog can attest non-use if
  it durably recorded first use before admission and its removal floor now bars
  every covered grant. Bind the grants and removal generation in a distinct
  signature domain. An absent head proves neither non-use nor stream clearance.

Fleet verifies each proof against the frozen entry and counts it once.
`hirsel fleet remove --wait`, including its JSON timeout result, identifies the removal
generation and each outstanding node, incarnation and stream ID. The permanent head
lets a holder that was away return and clear. These entries stay outstanding, and the
removal stays pending, for as long as their cause lasts:

- the node is unreachable, or its catalog runs without its helper;
- the node was revoked from the roster, so no request reaches it;
- the operator changed the node's stream ID or root. The catalog queues a clear only for
  the stream its helper runs now, so the entry clears once the earlier stream plan is
  restored;
- the node lost its catalog state. Its new catalog refuses a request for an incarnation
  above its own;
- P never got a head, but its catalog recorded first use of the grant. It then refuses
  non-use, and with no terminal pair there is nothing to clear against.

The controller rechecks the pinned tombstone and records the signed
`FinishErase` designation before dispatch, only once Fleet time is at or past E and
every frozen stream entry is proven; whichever comes later designates. The helper rechecks that tombstone,
lists all pages under the exact Place prefix and deletes every current key
except the exact head. It repeats from the beginning until a complete pass
lists only the tombstone. Deletes of an already absent non-head key succeed
idempotently, including when helpers overlap. Shared stream roots, archives
and sibling prefixes stay outside the sweep. Every delete is plain, with no version
ID: under the bucket's versioning it leaves a delete marker, and the bucket's lifecycle
rule, not Fleet, frees the noncurrent bytes after
[`fleet.bucket.recover_days`](../operator-settings.md#fleet-bucket-recover-days) or more
(FLT-6 L1). An erased Place is unreadable through Fleet at once and recoverable by the
bucket owner until then. No lifecycle rule may expire a current object under the Fleet
prefix, the tombstone included.

A new catalog incarnation or another eligible host can take over either step.
Fleet persists and signs a new designation for the same removal and claim,
including the pinned pair when known. The successor can recover the winning
head or repeat the authorized sweep even if its predecessor is still running.
A delayed old completion cannot acknowledge the new designation.

#### Settlement and subsequent sweeps

Every erase that ends yields one `SeatEraseEnded` with the job's identity and claim, and
the reason if it failed. The catalog reports a failure with the Place's name and reason,
signs nothing for it and keeps the job, so the controller's repeated order tries again.
The catalog durably matches a success to the job and signs `RemoveReceipt` only for
Finish. The receipt binds the entire designation and claim in a distinct
signature domain. Fleet verifies the signer and current designation, records the
receipt and independently GETs the exact terminal head after the sweep. The
settlement commit checks that the verified designation is still current. A 404,
malformed head, wrong binding or ambiguous read leaves the removal pending.
So does a head recorded under other bucket coordinates than the controller's, and the
controller reports that as a failed erase.
After restart Fleet can repeat the read. A directory completion cannot settle
a Bucket job.

`Removed` means the serving head cannot come back. A delayed genesis create
fails its absence condition and a stale writer fails its old tag. A late
immutable PUT can still publish an unreachable object after a clean LIST.
The janitor's entry for P first exists at the `FinishErase` designation, never
before: a janitor restarted inside a retention window has no entry for P and issues no
request under it. From the designation Fleet keeps the prefix, removal claim and
terminal identity discoverable by its janitor across settlement, restart and handoff.
The janitor rechecks the tombstone and repeats the non-head sweep. It backs off after
clean passes to a finite periodic LIST and resets the interval on finding debris
(STORE-SPEC §12.3). An entry is settled once its interval reaches
`tombstone_sweep_period_ms`. The named setting `tombstone_sweep_lists_per_s` caps the
LISTs a second spent on settled entries only. An entry still backing off, including one
reset by debris, is listed at its own due time and is not counted. Settled entries are
visited in key order after the cursor `fleet.sweep_cursor`, a row in the control Store
that wraps at the end and survives restart, so a restarted janitor resumes at the entry
after the last one it committed and no restart pattern starves the tail. The cursor
commits in the same transaction as the pass's entry updates, never once per LIST. When
the ceiling stretches a round of the settled entries past `tombstone_sweep_period_ms`,
the controller reports the stretched round as owed beside the period. It does not cap
or refuse. An entry recorded under other bucket coordinates than the controller's is
not swept. The controller reports it as a failed sweep and tries it again a period later. The permanent cost is one head per removed Bucket Place.

#### Retiring a registered Place

A caller with the remove right sends `RetirePlace(key, birth)`. An administrator uses
`place-retire`, or `fleet remove` with the Place's number. All three end the birth in one
controller transaction, which marks the record `Retired`, frees the key, returns the
charge once to the scope, namespace and tenant that paid it and, when the Place is seated, records
`Removing` for its number. The answer waits for that commit to be durable. A caller that
cannot reach the controller gets no confirmation and retries. A repeat reports the same
retirement. Naming the exact birth means a delayed retry cannot end a later one.

Retirement is global from that commit. It does not wait for the owning host, for any
other Place, or for deletion. The controller refuses every later want, reservation, order
and fork source for the birth. No Place is removed because another was.

Erasure is separate and `PlaceErasure` reports it:

| Value | Meaning |
| --- | --- |
| `EraseNothing` | the birth was never seated |
| `EraseOwed(place, generation)` | the removal is recorded; the tombstone or the sweep is outstanding |
| `EraseKept(place, generation, until_ms)` | the tombstone is pinned and history is kept until then |
| `EraseDone(place, generation, evidence)` | the sweep is verified. `evidence` is the eraser's node, incarnation, claim and signed receipt, or absent when no host ever founded the number |

Any eligible eraser can supply that evidence, so a lost host does not block it. The
retirement stands and the charge stays returned however long erasure takes. The host's own
request and retained counts still fall only at the pin and at `Removed`.

A refused order or an aborted fork removes only the number. The birth stays live and
charged, and its next want seats it at a fresh number.

### The link endpoint is a helper the host starts

The catalog host starts the link endpoint through the launcher, as it starts `certs@1`
(CERT-9). No operator command runs beside the host.

- **The helper.** `fleet_link/main` in package `fleet`, installed as
  `libexec/hirsel/fleet_link`. Package `platform` imports nothing of `fleet` or `quic`:
  the host knows the helper by its name in the product's helper table and by the frames
  it answers on its Fleet link listener.
- **When it runs.** On an enrolled host with `host.fleet.listen` set, from the end of
  the host's reconciliation with its launcher until the host stops. The host passes the
  node number, its incarnation and the enrolled seed's roster row as launch words. When
  the helper ends, the host starts it again under its usual backoff. The launcher runs one
  helper at a time: a host that restarts asks for one under the new incarnation, and the
  launcher ends the earlier incarnation's helper before it starts it.
- **Its grants.** A clock and randomness, the UDP socket the launcher bound on `host.fleet.listen`
  with UDP send,
  connect to `fleet-link.sock`, the host's Fleet link listener (launch.md "The Fleet link
  listener"), and no grant on `operator.sock`; and a read-only view of `STATE/fleet`,
  which holds the link identity `key.der` and `cert.der`. It holds no Fleet key and no
  bucket right.
- **What it does.** It joins the roster under the node and incarnation it was started with, passes each order to the host as `AssignAsk`,
  `MoveAsk` or `RemoveAsk` and returns the host's answer to an assignment, repeats its
  last answer to a resent order, and reports 4096 bytes for each of the host's `running_places`, which it reads with
  `NodeAsk` once a second, every second. The host verifies every order.
- **Registration.** The helper sends the catalog's due rows first: each due want
  (`PlaceNeedAsk`), then each due registration row (`RegistrationDueAsk`), sent back to back as
  the controller acknowledges them. Then it pages through the catalog with `RegistrationAsk`.
  A registered Place with no assignment row is absent: it has no seat to report. A group
  advertises its name and incarnation, which for a registered Place are its birth and
  namespace generation. Its seed and key stay out of the row. Inventory reads leave cold
  Places asleep. The controller records each announcement under the
  authenticated node and incarnation. The helper sends a row in chunks that fit the
  datagram limit. The controller acknowledges offsets for that row's digest and
  publishes the row after verifying its complete contents. A withdrawal retains its version so a delayed
  announcement cannot restore it. A lookup returns metadata only for the current
  serving or draining incarnation.
- **Failures.** With no link identity in `STATE/fleet` the helper ends and `hirsel host
  show` says `LinkIdentityMissing`. A helper crash changes no host state: the node's
  incarnation is the catalog's, so every assignment and reservation stands.
- **Deleted.** The fleet `join` command, `fleet_join/main`, `libexec/hirsel/fleet_join`, the
  identity poll and the exit-75 rule.

Rejected: moving the host's entry into package `fleet` (the one platform host image
would be built from a host application, or a Fleet host and a lone host would run
different images); a hook in `platform` that an outer entry fills (the entry that fills
it is that same host application, and the catalog host would bind a UDP socket and run
QUIC in the process that owns the catalog, where a link fault would end the host and
raise the node's incarnation).

### Fleet time

Fleet time is one monotonic clock for the whole Fleet, dating `HORIZON` records in Fleet Bucket Places (STORE-SPEC §12.6).

- **The clock.** `now` is the controller's synchronized clock lower bound, or unavailable when no synchronized clock reading is present.
- **The durable reservation.** The control Store holds one row, `fleet.horizon_clock = reserved_ms`. A controller signs a time `t` only when `t <= reserved_ms` without a durable write per proof. To sign past `reserved_ms`, it first commits `reserved_ms = now + fleet.horizon.time_reserve_ms` ([`fleet.horizon.time_reserve_ms`](../operator-settings.md#fleet-horizon-time-reserve-ms)) in its ordinary durable commit. Within a tenure, the signed time is `max(now, last_signed)`.
- **Takeover and obligations 2 & 3.** At takeover, the successor reads `reserved_ms` from `fleet.horizon_clock` and answers `TimeUnavailable` until its own `now >= reserved_ms`, then commits a new reservation and signs. A deposed controller that has not yet noticed can still sign up to its own `reserved_ms`, and cannot extend it because its commit is fenced by the control Store's writer claim. Thus Fleet time for every scope never decreases across tenures (obligation 3), never runs ahead of a synchronized clock, and every signed `HorizonTime` names the scope's newest decided revision at signing (obligation 2).
- **The service.** A host's Catalog asks the controller `HorizonTimes { scopes }` on the peer-authenticated Fleet link. The controller answers per scope with `HorizonTime { fleet, scope, revision, retired: false, time_ms }` and its Ed25519 signature under the Fleet assignment key, or `NoPolicy` when the scope has no decided policy revision, or `TimeUnavailable`. The controller signs a scope at most once per millisecond and reuses the signed bytes within the same millisecond. A link resends its one outstanding request until answered; the controller answers a retry of the request it last answered for that link incarnation with the same bytes and signs nothing new. Only the Fleet link relay carries these requests and answers to and from the host: the host's operator socket refuses them.
- **The host coalescing rule.** A serving child asks its host for a fresh proof (`PlaceHorizonTimeAsk`). The host keeps at most one `HorizonTimes` request in flight to the controller. An ask is answered only by a `HorizonTimes` request the host sent **after** the ask arrived: asks that arrive while a request is in flight coalesce into the next request, and a cached proof never answers an ask.

### A release changes the horizon policy

Every Fleet Bucket Place has an immutable **scope** fixed on its Place row at Placement and carried unchanged across moves: `Group(group, incarnation)` for a root group's own Place, or the [identity](#place-identity-and-the-registry) `(namespace_generation, birth)` for a registered Place. Each registered Place has its own scope and history, so a restore reads one Place and a retired birth's history cannot be continued by another. A Directory group never has a horizon and refuses `pitr_days`; a standalone Directory Store, opened by an operator or tool outside the Fleet, is likewise outside the horizon protocol.

A fork resolves a live source through its creating Catalog. The Catalog signs the Fleet key, link node and incarnation, source birth and namespace generation, allocation attempt, identity scope, expected StoreId, restore attempt and job generation. The controller derives the Place number from the original allocation and checks its requesting node, live registry record, current registration, removal state, immutable scope and observed StoreId in one snapshot. A matching live source returns the settled holder node, the incarnation that node runs as now and the observed head epoch. An open move, an unsettled holder or a registration that the restarted host has not renewed yet makes the lookup retryable. Every authenticated reply binds the full query in a separate Fleet signing domain. This reply locates the holder for the settle barrier. The worker reads it only over a `Read` fork link (FLT-10 "Fork links"). A fork naming a cut first asks Fleet to open its scoped pin. A live pin supplies the
staged generation even after the parent retires. If the pin has lapsed or is absent,
an eligible live parent supplies the ordinary fork point. With no eligible parent,
a lapsed pin returns `CutExpired` (0x15) and an absent pin returns `SourceMissing`
(0x0d). A different Room partition or template cannot open the pin.

At Stage, Fleet records the canonical base LOCATE rows in generation-scoped chunks.
A directory under SHA-256 authenticates each chunk by its final sequence, row count
and digest. Reserve verifies the live pin and acquires its index reference in the
transaction that installs the hold. A lapse at reservation returns `ForkCutLapsed`
and withdraws the candidate number. A hold keeps the index through renewal and seating.
Retained removal releases it. GC collects the index after its last pin or hold.

Once Found publishes and its write link drains, Fleet inspects the child's published
head, retained base rows and own objects. It runs the Store graph and Cold-edge checks
and Runner reads the release and Describe from the same snapshot. Aggregate byte,
request, work and elapsed-time limits admit this inspection. Fleet persists the result
against the reservation, plan, index and exact genesis. Signed finish verifies that
receipt, rechecks the head, own objects and retained rows, and reads zero inherited
packs. Replaying a committed finish returns the recorded order after first claim.

- **The table.** `fleet.horizon_revisions[(scope, revision)] = { days, committed_at_ms, request, signature }` in the control Store holds every decided revision for a scope, kept while any Place of that scope is not yet `Removed`. `fleet.horizon_requests[(scope, request)] = n` records each deploy request's outcome, a decision or a no-op, as the revision prefix `1..=n` it returned.
- **The decision (obligation 1).** The deploy transaction that records a release compares the subject's `pitr_days` with the scope's newest revision. Equal days decide nothing; different days, or a first `pitr_days`, decide revision `newest + 1` (dropping `pitr_days` decides `days = 0`). Replay of the same `request` returns the prefix it returned first byte-equal, whatever was decided after it, so revisions for a scope are consecutive from 1. `committed_at_ms` `C` is `max(now, reserved_ms)`; if the controller's synchronized clock is unavailable, the decision is refused `TimeUnavailable`. The controller signs `HorizonPolicy { request, fleet, scope, revision, days, committed_at_ms }` under the Fleet assignment key in the same turn and answers `TimeUnavailable` for that scope on `HorizonTimes` until `now >= C` (obligation 2).
- **Delivery without a gated cutover.** There is no cutover wait or install receipt: the release proceeds and each Place installs missing revisions at its next cut. The Catalog asks the controller to decide a root release against its signed Place scope. The controller answers only the host that holds the seat, at the incarnation that took it or a later one, so a restarted host can still update its Places. The Catalog stores the returned list before starting a candidate or accepting the first order for a registration with a policy. The controller includes the scope's current list when it sends an assignment or move to another host. A host stores the scope's whole Fleet-signed revision list (`platform.horizon_policies[scope]`) after verifying each signature under the pinned Fleet assignment key, and every Store-opening launch (`Serve.horizon`, `ClassInstall.horizon`) carries the full list `1..=n` in order so a cold Place waking across multiple changes installs each revision without a gap.

### Place history retention

```text
place-history FLEETKEY NAMESPACE BIRTH DAYS REQUEST
```

An administrator sets one registered Place's history on the controller's local socket.
`FLEETKEY` is the 64-digit hex Fleet assignment key, `NAMESPACE` the decimal namespace
generation, `DAYS` a decimal `u32` and `REQUEST` a decimal `u64` (zero is valid for both).
`DAYS` 0 removes the policy: new changes no longer keep their history.
Use a fresh request for each change to a birth. The controller refuses an unknown
birth, and a scope that is neither a group nor a registered Place, with
`PolicyInvalidScope`.

The command submits `DecideHorizonPolicy` with the identity scope, `Some(DAYS)` and the
request. It requires a nonempty prefix with consecutive revisions from 1, verifies every
signature against `FLEETKEY` and the exact scope, rejects repeated signed requests and
adjacent equal day counts, and requires the last revision to match `DAYS`. A submitted
request that appears earlier in the prefix is inconsistent with replay. Equal days record
the request against the existing prefix and sign nothing. Replay returns the original
prefix even after later decisions. The answer proves neither the latest policy nor its
installation on a host.

### What this adds below userspace

Three points reach below Fleet, and each slice that depends on one names it.

1. **Seat rights reach the runner, not the entry.** Taking a `Secret`, a `Cred` and a
   `Net` from the launch inside `runner.operate` is a way to receive authority that a
   program's entry signature does not show, open to package `runner` alone. A streamed
   seat also imports one launch-scoped journal slot into that Runner's backing. The
   launcher transfers its descriptors and Store implements the slot protocol.
2. **A removal claim without an open.** Store installs or recovers the terminal
   head under the removal Permit and exposes its detached pair and ORIGIN for
   independent verification. The eraser never opens a serving writer.
3. **Place numbers never reused.** The Place number space is consumed by removal and the
   controller's Place table is unbounded in number, bounded in live Places.
4. **Named link grants.** An `s3` link grant (`LinkGrant { root, any, named, keys }`)
   admits its `named` operations only for `root ‖ k` with `k` in its sorted, unique
   `keys`, so a fork link can serve a closure or a planned key set and nothing beside it.

### Implementation slices

1. **Signed Place.** `Assignment.place`, the `v3` contexts, `AssignAsk` and `MoveAsk`
   with the Place, the `platform.assignments` row, the one-Place rule, and the
   controller's signer. Law `assignment_wake` (RUNNER-SPEC §14.7) gains: a signature
   over the layout without `place` is `Denied`; a second Place for a group and a second
   group for a Place are `Place(recorded)` with the generation floor unmoved. Law
   `fleet_deploy_delivers_signed_order` runs on the new order. Depends on nothing.
2. **Enrollment.** The controller allocates the ID at token redemption. The host
   pins the seed's coordinates and assignment key in `platform.node`. Law
   `node_incarnation` checks refusal of a conflicting seed.
3. **The link helper.** `fleet_link`, its start and restart by the host,
   `host.fleet.listen`, and the deletions. A deploy starts the group. After the host
   restarts, it refuses an order signed for the earlier incarnation and takes one for
   the new incarnation without operator action. Killing the helper leaves the
   incarnation unchanged. Depends on slice 2 and on the launcher's helper start that
   `certs@1` uses.
4. **The seat.** The credential settings, the seat on the serving launch, the rights
   descriptor's bucket rights, `runner.seat`, `Seated`, `NoSeat` and `NoCredentials`.
   The native law `lost_runner_claim_precedes_destination_open` checks seat selection.
   A deployed group's head appears
   at `<prefix>place/<P>/` and the controller binds it; a group whose `configure` returns
   its own Bucket backing serves nothing and no object is written under any prefix; a
   group entry that asks for the seat's rights as parameters fails admission. Depends on
   slices 1 and 2, the rights descriptor, and point 1.
5. **A move between two hosts.** No new mechanism. Law
   `fleet_move_deposes_previous_holder` runs on two host processes with their launchers:
   the source's child ends `Deposed`, the destination serves the rows the source
   committed, and a destination restart before `PlaceOpened` recovers by own-claim.
   Depends on slices 3 and 4.
6. **Removal.** The Place table keyed by number, `Removing` and `Removed` in the kernel
   and its abstract specification (K8), the remove command, `remove_message`,
   `RemoveAsk`, `EraseSeat`, `SeatEraseEnded`, the terminal head
   claim step in `store`, and `store_erase`. Law `fleet_remove_erases_only_under_claim`:
   removal of a Place held on another host deposes that holder before the first erase and
   leaves only the verified tombstone after a sweep. A replacement finishes after a crash at any
   delete. A claim that meets a later serving pair erases nothing and answers
   `StoreKept`. Fleet refuses another deploy for P. A host-local retire with
   `Delete` preserves every object of the prefix. The kernel cases join `hirsel fleet sim` (T0). Depends on slices
   1 and 4 and on points 2 and 3.

   The implementation must demonstrate each removal law red first.

   - `fleet_stream_grant_precedes_use` races the first grant with removal and
     crashes the controller on either side of commit. A host cannot create a
     hold or pin with an unrecorded grant. Failed moves, changed stream IDs and
     checkpoint/reopen preserve every granted identity. Missing provenance blocks
     final erase even when the ledger reads empty.
   - `fleet_removal_waits_for_an_absent_holder` and
     `fleet_removal_survives_controller_restarts` cover one holder. The law for a history of
     holders is still to be written: it moves P from its standalone genesis host
     through stream hosts A, B and C. Checkpoint away A's sealed tail while A is offline with a pin. Restart the controller after tombstone install.
     Check that the terminal head remains readable, the operator's outstanding
     list names A, and the eraser receives no final order. After A returns and clears, the same removal finishes
     with only the pinned tombstone listed. A moved standalone Place with a
     proven empty ledger also finishes. Neither history deletes the head.
     When P has a HORIZON record, clearing is not enough: the removal is
     `Retained` until Fleet time reaches its end E, the listing in that time holds
     the tombstone, the receipt and everything the receipt's head retained, and the
     eraser receives no final order before E. After both A's clearance and E, the
     removal finishes with only the pinned tombstone listed.
   - `terminal_clear_shared_batch` shares a batch with a second
     Place and delays a pre-detach hold. Crash after row removal, after durable
     pin release and before receipt delivery. Redelivery finishes once. After
     the first sweep, a fresh stream election rebuilds only the second Place's pin
     and its acknowledged data remain readable. A 404, wrong Store or unreadable
     head before clearance produces neither a release nor a receipt.
   - `fleet_finish_erase_requires_stream_proofs` delivers forged, stale,
     wrong-stream and duplicate receipts while one entry is outstanding. None
     releases that entry. Exercise roster eviction alone, credential revocation
     alone and a still-pinned retired host's stream. Only the complete retirement
     proof closes it. Change the head before final dispatch or erasure and observe
     zero deletes. With all proofs and the matching head, crash and redeliver the
     final order and observe one settlement.

7. **Fork links.** The `s3` named grant (laws L1, L2); the Store
   service's `journal_fork_links` with its pool and budget (L3: the fork-role terms equal
   the FLT-6 (6) table; L4: a `Found` link refuses a live slot's prefix, the stream root
   and the parent); the launcher offer and decision, the Catalog's `ServeFork` and the
   helper's `fork_transfer` (L5: a reader off the signed holder or generation is `Denied`;
   L6: a found off the signed hold or with an uncharged key is `Denied`; L7: `Pool` is
   redispatched exactly once and `Overlap` is terminal; L8: a fork worker's set 3 holds
   coordinates and its links only; L9: under tape both dispatches answer the digest with no
   offer); and the workers on `s3.relayed` (L10: the link server refuses a parent write,
   an unplanned key, an unconditional `Put` and a code object outside the closure, and the
   worker ends `Denied` with zero writes). End-to-end: `fleet-bucket-place-fork`,
   `local-bucket-place-fork` and `local-bucket-place-fork-recorded`. Depends on slices 3,
   4 and 6 and point 4.

#### Registered Place removal laws

| Law | Schedule | Required observations |
| --- | --- | --- |
| `fleet_removes_registered_bucket_place` | On a Serving host, seat two registered Places at P1 and P2. At the object service park a copy of P2's genesis head PUT before it evaluates `If-None-Match: *`. Let another copy found P2. Retire P2's birth through a Places grant and, in a separate run, through `fleet remove --wait --json`. Keep serving P1 and the granting Place during removal. Release the parked request after Finish. | An independent paged LIST of P2 after the sweep contains exactly `head`. GET validates the tombstone for P2's Store and removal claim. The parked PUT gets 412, a serving open returns `PlaceRemoved`, and the head bytes and tag stay identical. Fleet reports `Removed`. P2's Front returns 404, and after a restart the original ensure operation answers `PlaceGone`. The charge is returned once, before the sweep. Successful routed requests to P1 and the granting Place during and after removal establish continued service. P1 retains its objects and acknowledged data across P2's sweep. |
| `fleet_removal_of_evicted_owner_names_an_eraser` | Seat P2 as above and evict its owner. Give another connected Serving catalog the Bucket enrollment, attestation key and installed eraser, with no local group. Retire P2's birth. Delay the first eraser during Finish and redeliver the job to a new incarnation. In a separate run give the recovery catalog an unrelated same-name group. | The retirement answers `EraseOwed` before any eraser runs. Before any external credential confirmation, the signed order names the eligible eraser, its incarnation, P2 and the exact claim. Both helpers can retry deletes. The provider records one winning tombstone. An earlier incarnation's reply leaves the new job pending. Only the matching launcher completion, verified receipt and independent terminal GET settle it, and `EraseDone` then carries that eraser's receipt. A complete LIST after the sweep names exactly that tombstone. The unrelated group's rows and Store survive. |

For the first law, run it twice: with no policy, and with P2 under a
one-day policy. With no policy, release an admitted immutable PUT after
`Removed`, read back the same terminal bytes and tag, restart the janitor and
observe it delete the orphan; a subsequent clean pass still schedules another
LIST. Under the policy, the waiting remove returns `Retained { until_ms }`; before
that time the janitor has no entry for P2, every object the receipt's head
retained is still readable, and no `FinishErase` is designated; at that time the
removal finishes as above.
Compare the sibling's object keys and tags across the sweep before issuing a
new sibling write. Read back an acknowledged sibling value through its route
and exercise the granting Place through its serving endpoint.
