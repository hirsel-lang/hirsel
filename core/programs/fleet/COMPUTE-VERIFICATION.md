# Compute verification

The [Compute specification](../../../docs/spec/compute.md) defines COMP-1 through COMP-10.

## Reservation and observation boundaries

The [session codec](../compute/session.hirsel) frames each declaration or event with a little-endian 32-bit length. The maximum payload is 65536 bytes. The host supplies the authenticated caller, principal, policy, budget revision and verified publisher result. A dispatcher can query an uncertain attempt once under the original identity. That query closes the attempt to further placement.

[Compute hosts](compute_host.hirsel) use three bidirectional Fleet streams. The dispatcher sends a reviewed demand to the desk. The desk seeks one expiring worker offer, then commits the grant after the dispatcher stream accepts it. The dispatcher pins the credit and sends the declaration on the worker exchange. Only a confirmed checkout authorizes transfer. The host must drive the Fleet links, deliver reset events, poll the offer at its deadline and retain running charges through publisher and child drain. Each worker sample can shrink the hard grant. Consumed observed margin stays spent until a fresh sample.

[The dashboard publisher](feed.hirsel) takes a directory grant for the feed directory and replaces `fleet.json` atomically. Each file contains a complete version 1 base and up to 32 contiguous deltas within 256 KiB. Readers use the latest delta's timestamp and sequence. Attempts expose an eight-digit hexadecimal display identifier derived from the reviewed declaration. This identifier carries no authority.

## Deterministic safety obligations

The verification obligations cover one worker with unbounded requests and placement grants.
Each invariant names the rule it follows from:

| Component | Invariant | Statement | Follows from |
|---|---|---|---|
| Worker admission | `NoOverAdmit` | `residual[d] >= 0` for every dimension; every hold, occupancy, and start term is charged until its single return | COMP-2 physical ledger; COMP-3 credit transitions |
| Worker admission | `EscrowBalance` | `free[p] + count(charged[p]) + frozen[p] = assigned[p]` at every stable state of a run | COMP-2 spending ledger, donor surrender |
| Worker admission | `NoOverLimit` | live executions of `p` in cell `c` `<=` effective `allocation[p][c]` | `EscrowBalance` and `EscrowConservation` |
| Worker custody | `RetireOnce` | each Redeem charge and each Mint hold is returned exactly once, by the event matching `(host, run, serial, owner epoch, desk session, generation, principal)` | COMP-3 retirement table |
| Worker custody | `ActivateOnce` | user code holding grants starts at most once per `(run, serial, generation)` | COMP-3 **Activate**; COMP-4 inert create |
| Worker custody | `AccountBeforeMint` (by `ReapBeforeMint`) | no Mint in a `run` before the empty-custody acknowledgement of that run's own launcher session | COMP-5 |
| Worker custody | `HandleFresh` | the worker accepts a checkout only for the authorized principal and the live credit and checkout generation | COMP-6 |
| Attempts | attempt deduplication, `LateUnknownId` | a repeated attempt replays its outcome; one below the retirement floor never runs | COMP-4 attempt identity |
| Attempts | `RunFence` | no attempt, credit, or handle of an earlier `run` acts in a later one | COMP-4 restart fence; COMP-5 step 1 |
| Placement | `OneLiveCredit`, `SingleUse`, `OrdinalFresh`, `GrantExclusive`, `WithdrawIsFinal` | as stated in COMP-3 | COMP-3 credit protocol, desk sessions |
| Dispatcher | `TotalOutcome` | every living invocation ends in exactly one outcome within 3 worker exchanges, 5 placement asks, 1 spill, and `5 * t_place + 3 * t_ex` | COMP-4 budget and finite local resolution |
| Dispatcher | `OutcomeSoundness` | `Refused(*)` only if no exchange may have had an effect; ambiguity is never downgraded | COMP-4 ambiguity is sticky |
| Dispatcher | `EffectfulNeverRedispatched` | after an ambiguous send of an `effectful` attempt, no create for it is sent to any other worker; only its original worker is queried or replayed, and only by the coordinator instance holding its session | COMP-4 effectful class, sessions bound to one coordinator |
| Federation and escrow | `EscrowConservation` | `sum_w assigned[p][w]` at each worker's installed epoch `<=` effective `allocation[p][c]` | COMP-2 decrease then increase, one acknowledgement per increase |
| Federation and escrow | `TransferOnce` | each transfer's rights are applied by its recipient at most once and never restored to its donor | COMP-2 in transit until applied |
| Federation and escrow | `AllocationConservation` | `sum_c` effective `allocation[p][c]` `<= limit[p]` | COMP-8 decrease before increase |
| Federation and escrow | `SpillDepth <= 1` | no create is placed by more than two placement tiers | COMP-8 one-hop spill |
| Non-interference | boundary check | compute modules import neither `OutboxCmd` nor `Key` from `types.hirsel` (build-time) | COMP-1 |
| Contained Wasm | reference-entry equivalence | results, step counts, failure order, and replay tapes equal the pinned reference entry with CoW off | COMP-7 |

Timed assume/guarantee liveness obligations are separate from clock-free safety kernels
([FLT-7 K7](../../../docs/spec/fleet.md#flt-7-proof-ready-protocol-kernel-contract-k1k13)), under the COMP-3
liveness assumptions (`delta`, `sigma`, `phi`, `h`):

| Property | Start event | End event | Extra assumptions | Bound |
|---|---|---|---|---|
| `MintLatency` | a slot becomes `SlotFree` (or a class's incremental vector starts to fit) | its `Offer` is ready at the active desk owner | worker not cordoned, overloaded, or closed; fewer than `W` in-flight offers and starts | `sigma + delta + sigma` |
| `StrandBound` | an offer at a desk becomes unredeemable (its desk or the dispatcher it was granted to is lost) | the slot is `SlotFree` again | the worker stays up | `h + sigma` |
| `ReOffer` | competing demand for `W`'s class appears at reachable member `B` while `W`'s offers sit at unreachable `A` | a fresh offer from `W` is ready at `B` | (i)–(vii) of COMP-3 | `phi + h + 2 * (sigma + delta)` |
| `OrphanReclaim` | an `effectful` slot becomes `SlotInert` and its handle is never delivered | the slot's charge and occupancy are returned (**Retire**) | the launcher acknowledges a child's end within `k_end` of its kill | `a + sigma + k_end`, with `a` the activation hold |

## Statistical placement laws (1k, 10k, and 100k logical workers)

Placement quality is checked statistically across paired seeds and open-loop arrivals in one
logical-worker [Fleet placement simulator](placement_sim.hirsel), against exact
independent oracles. Fault-free closed-form oracles require their stated preconditions; crash,
message-delay, and partition schedules are verified as separate fault/liveness cases:

- **Burst bound (deterministic oracle).** *Preconditions:* a homogeneous eligible class with
  reachable workers and shard primary, dispatcher pending caps `>= N`, per-connection and
  per-principal outstanding-grant allowances `>= N`, start concurrency per worker `>= W`, all
  `f_i` free slots already funded and offered (or bounded mint/grant/delivery RTT `<= r`),
  per-slot start service time `<= s`, window `W`, caller deadlines `>= t`, no binding principal
  limit, fair service, no failures, and no slot releases within `[0, t]`. *Oracle:* creates
  started by time `t` are at least `min(N, sum_i min(f_i, W * floor(t / (s + r))))`. Includes
  **zero-slack conservation**: `N = sum f_i`, `W = 1`, `deadline = max_i f_i * (s + r)` with zero
  creates left unstarted.
- **Immediate creates (deterministic oracle).** *Preconditions:* `N` no-deadline creates for one
  eligible class all arrive at a reachable placement tier holding `q` ready matching-class offers
  with rights for their principals, within an observation interval in which no offer is minted,
  withdrawn, or expires, no other create arrives, and per-connection and per-principal
  outstanding-grant allowances are `>= N`; no binding principal limit, fair service, and no
  failures. *Oracle:* exactly `min(N, q)` are granted and the remaining `max(0, N - q)` terminate
  as `PlacementMiss` (`Refused(Capacity)`).
- **Steady-state blocking (Erlang-B statistical oracle).** *Preconditions:* a homogeneous
  single-class pooled loss system with `C` total funded slots, open-loop Poisson arrival rate
  `lambda`, mean occupancy `1 / mu` (offered load `A = lambda / mu` Erlangs), no waiting
  (no-deadline arrivals), no binding principal limit, no failures, and a maximum gap `d` from a
  slot's release to its next redeemable offer plus grant delivery (`d <= MintLatency + delta +
  sigma`), which the driver holds fixed and independent of system state. *Oracle:* a slot is unavailable for its occupancy plus at most `d`, and Erlang-B is
  insensitive to the holding-time distribution, so the refusal probability lies in
  `[B(C, A), B(C, lambda * (1 / mu + d))]`. The simulated refusal rate must fall inside that
  interval widened by its 99% binomial confidence interval over the paired seeds. False
  `Overloaded` is tracked separately (COMP-3).
- **Weighted fairness (deterministic oracle).** *Preconditions:* principals `p` and `q`
  continuously waiting and eligible at one shard over an interval, unit of service one grant.
  *Oracle:* `|g_p / allocation[p] - g_q / allocation[q]| <= 1 / allocation[p] + 1 /
  allocation[q]`, where `g` counts grants in the interval (the self-clocked fair queueing bound
  of COMP-3's desk choice). With allocations 10 and 30, four contested grants split 1:3.
- **Zero spill while home capacity is available.** *Oracle:* no spill follows a home placement
  decision at whose instant the home desk held a ready matching offer with a right for the
  principal. Offers in flight to the desk are not ready.
- **`ControlLiveness`.** *Model:* each host has one egress queue and one ingress queue,
  each first-in first-out at the host's declared `compute_egress_bps` or
  `compute_ingress_bps`. Every Compute link into one host is saturated: it always has
  stream data to send. Control traffic follows its ordinary timers. *Preconditions:* those
  of COMP-10, and every control deadline carries at least `control_slack` of slack beyond
  its delivery bound without Compute traffic. *Laws:*
  1. **One burst at egress.** A Compute burst is committed only when the sender's egress
     queue is empty, and no burst exceeds `burst_bytes(s, d)`. At every instant each
     egress queue therefore holds at most one unserved Compute burst.
  2. **Ingress envelope.** For every link `s -> d` and every interval of length `T`, the
     Compute bytes that arrive at `d`'s ingress queue from `s` are at most
     `burst_bytes(s, d) + T * share_d / 8`.
  3. **Deadlines.** No A/B heartbeat or `Directory[K]` renewal deadline is missed.

  From 1 and 2, Compute adds at most `8 * burst_bytes(s, d) / E_s` to a control packet's
  wait at its sender and `8 * sum_s burst_bytes(s, d) / I_d` at its receiver, and COMP-10's
  burst cap makes each at most `control_slack / 2`. *Negative control:* with the egress
  clock removed, law 1 fails in the same run.
- **Separate fault, overload, and recovery cases.** Asymmetric-partition re-offer within
  `ReOffer`, stranded offers within `StrandBound`, unclaimed inert checkouts within
  `OrphanReclaim`, and metastability recovery after excess load ends.

## Fleet observations and candidate checks

The [reporter and collector](compute_pulse.hirsel) use a dedicated worker-to-controller
stream with opening byte 4 and the same bounded Compute frame. The controller reads
`identity/compute.json` as `Config` at startup. Include the controller and each worker
by certificate pin. Missing profiles confer no rates. Rates apply at enrollment.
A connected peer may report only its own name, node and current incarnation.

The service unit mounts Linux load average, memory and CPU pressure files read-only
under `STATE/fleet`. The worker reads `capacity.json` as `Allocation` there and checks
catalog enrollment and Journal readiness. The trusted job broker supplies
`qualification.json` as `List[Qualification]` in the same directory, with at most one row
for the active selection and one for the candidate that may replace it. It must bind each
launcher record to the matching pinned attempt before reporting the result. A test
process may exit successfully with failing tests, so the broker must also verify the
test result. Only the broker can attest the wrong-role refusal, Depot verification,
reserved resources, shield holder and drain. The build must be an ordinary one: a release
build never counts, so the qualification client's configuration must have no
`release.policy` or `release.audience`. Missing or expired evidence confers
no rollout authority. One process writes every row of a generation, so `reserved` counts
once for each generation and the sum must equal the sample's.

The Fleet node writes its current incarnation as decimal text to `incarnation` in the
same directory. The Compute worker uses that number as its pin's `run` and exits when it
changes, so evidence from an earlier incarnation never carries over.

Mount the operator's single generation directory read-only at both
`STATE/fleet/rollout` on workers and `STATE/identity/rollout` on the controller.
The active selection and journal are read separately. The controller writes
`/run/hirsel-fleet-feeds/proofs/<candidate>/worker-<name>.json` for each of these that
has its own evidence:

- The active selection, while it is unfenced. The journal plays no part, so receipts
  continue between writing the selection and reconciling the journal.
- A candidate whose journal phase is `prepared` or `refused`, whose epoch follows the
  active one and whose previous generation is the active one. If the active selection
  is fenced, the evidence must also show that it drained. No other phase is eligible.
  A candidate of the active generation itself is ignored until that selection is fenced.

Evidence counts only for the exact candidate, epoch, previous generation and policy it
names, and the policy must be the controller's. A new activation needs a new build and a new
passing test, even when it selects the same generation again at another epoch. Nothing proven
under the earlier one carries over.

`at_ms` is the time of the oldest check behind the evidence, not the time it was written, so
repeating a cheap check cannot renew a costly one. A receipt expires at the earlier of six
seconds after sampling and thirty seconds after `at_ms`. It is never extended: the next one
needs a new sample and current evidence.

Its `workers` holds one pin, the `worker`, `run` and `generation` that the build and test
evidence share. `run` is the node's Fleet incarnation in decimal. It changes when the Fleet
node restarts, not when only the Compute worker process does.

The coordinator supplies `STATE/identity/totals.json` as `Totals` for the active
generation. A stale snapshot stops dashboard publication. All these JSON records
use `std.json.typed`. The service binds the controller's `identity/feeds` to
`/run/hirsel-fleet-feeds`, where the dashboard reads `fleet.json`.

`identity/transit.json` is a list of [directed legs](live_disruption.hirsel) indexed by
source and destination node. A restart does not change it: a node keeps its address, pin and
failure domain until it is enrolled again as another node. Include dependencies from every
possible route for each leg, including relay fallback, and update the file when a route
changes. The controller reads it when it starts. An explicit empty list means confirmed
direct transport. An absent leg leaves the probe uncovered.
