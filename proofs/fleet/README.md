# Fleet specifications and proofs

Verification artifacts for the Hirsel Fleet per-Place move-authorization protocol
(`docs/spec/fleet.md`, `core/programs/fleet`). Run the move laws with `hirsel test` and
the election model and Veil proof with `proofs/gate/check` (`fleet`).

## Artifacts

- [`register_model.hirsel`](../../core/programs/fleet_kernel/register_model.hirsel) is the
  executable abstract specification of FLT-2. The Cranelift law requires
  `std.model.explore` to return `Closed` at three nodes, four epochs and three in-flight
  claims. It checks all six FLT-2 invariants and witnesses each boundary label, including a
  Permit CAS winner while its competing Permit is still in flight. A negative control keeps
  the old ORIGIN epoch on a successful CAS and requires `OriginEpochMatchesHead` to fail.
- [`move_world.hirsel`](../../core/programs/fleet_kernel/move_world.hirsel) checks the
  production `move_kernel.step_with` and claim rule against `reg_step` on every edge of a
  closed graph. Both runs model one Place on three nodes with three pending CAS operations.
  The fault-enabled run reaches epoch three with up to two permit issues, one timeout,
  one lost reply and one crash before or after a K11 persist. The fault-free run reaches
  epoch five with up to three permit issues. Both use a three-entry outbox and zero
  settled history. Restart replays committed outbox entries. A negative control forgets
  the open permit when processing a primary request after an undecided claim, crash and
  restart. `RegisterSimulation` must reject it.
- [Fleet move network laws](../../core/programs/fleet/move_network_laws.hirsel)
  follow the V1 model over the fixture's committed permit, conditional head write,
  replayed Permit, Continue launch and controller settlement observations. The
  directed UDP law requires four of the fault-enabled world's 14 witness labels,
  including two of its 10 transition labels. Its corrupted CAS attempt must be
  disabled at step 2. Seeded partition runs also check settlement with
  `std.model.follow`. Packet faults, failed head reads, and the Runner's lost
  reply before any controller notification have no V1 action.
- [Fleet N3 prefix corpus and restart/fault-point sweep](../../core/programs/fleet/move_restart_sweep_laws.hirsel)
  drives durable controller `PlaceRow` persistence on simulated disk across all
  8 deterministic single-draw restart/fault points via `tools/sim-campaign corpus-sweep`
  (wired into `//:core-fleet-n3-prefix-sweep` and nightly VOPR). Every restart checks
  exact durable `PlaceRow.kernel` and encoded `control_bytes` restoration, checks
  two-provider prefix replay across varied tail seeds, and follows every projected trace
  through V1 covering all 14/14 witness labels. Point 0 crashes before a recovery permit
  persists: the restarted controller keeps only the committed primary (same attempt and
  outbox sequence, no recovery claim to replay), and the sweep requires that witness too. Deliberate V1 state-loss controls
  (forgetting an open permit across restart after `ClaimUndecided`) are rejected by both
  the durable restoration oracle (`restart:forgotten-open-permit`) and `std.model.follow`
  (`model_follow:action_disabled`) and grouped cleanly by `core/tools/vopr/groups.hirsel`.
- **`FleetControl.tla` + `FleetControl.cfg`**: Bounded TLA+ model of shared controller
  election (FLT-3): the observer window and its reset rule, the progress-conditioned Adopt
  CAS, beats racing the Adopt, lost replies and deposed writers. TLC checks that at most one
  controller acts per progress epoch, that a deposed controller's write never lands after its
  successor's, and that every Adopt replaces exactly the head its window watched.
  **`FleetControlWitness.cfg`** must reach a successful Adopt. **`FleetControlNegative.cfg`**
  checks the pair alone (`expect_progress = None`) and must violate only
  `AdoptReplacesWatchedHead`. **`FleetControlCrash.cfg`** adds one process crash in any
  role at two controllers: a head PUT already sent stays in flight and is decided later, and
  its reply reaches only the incarnation that sent it, never the restarted process. The
  crash check keeps the original invariants and adds `CrashedWriteFenced`, which says that a
  crashed process's PUT never applies after a successor's write.
  **`FleetControlCrashWitness.cfg`** must reach a leader that crashes with a beat in flight
  and restarts, a successor's applied Adopt, and only then the bucket's refusal of the old beat.
  The model abstracts `elect_controller_checked` and Store open (If-Match on the head ETag).
  It does not cover the S3 client or Store code, clock skew, more than one crash, or three
  controllers under crash. Safety rests on ETag fencing alone: delivering the old reply to
  the new process breaks no invariant. The law `fleet_control_election_laws.hirsel` drives
  the same election loop against the S3 simulator.
- [`FleetMoveVeil.lean`](FleetMoveVeil.lean) proves fencing inductively for arbitrary
  node sets and unbounded epochs in Veil (Lean 4). A successful Permit CAS sets
  `writer` to the winning target. Continue preserves it. Settlement updates
  `incumbent` only when the controller observes a winner.

The Hirsel move models cap the open permit set at two. Veil checks fencing
with an unbounded open permit set.

[`FleetRefinement.lean`](FleetRefinement.lean) proves `reg_step_refines` for the
extracted register. From the extracted initial state at any pair of UInt64
bounds, each enabled step returning `.ok` maps to one `next` transition of
`FleetMoveVeil.relationalTransitionSystem`. There are no stutters. A refused
CAS removes an in-flight claim even though the head stays put. An operation
at the epoch cap cannot still expect the current head, since every pending
expectation was below the cap at issue. Counter overflow is a failed step.

`Project` relates the head, incumbent and list contents to Veil fields. Epochs
start at zero in Veil, so the register's epoch one and its unset permit epoch
both map to zero. Attempts carry a Permit or Continue tag because the two
numeric counters can overlap. Veil retains authorized targets after the
register forgets them. The proof relates the remaining authorization triples
by hiding the target, and derives the writer from the extracted `writer_node`.
[`FleetFencing.lean`](FleetFencing.lean) combines Veil's generated action proofs.
`register_fenced` gives every reachable register state a reachable projection
satisfying all ten Veil safety clauses and proves holder uniqueness directly
over the register's winner list.

Run [the extraction check](../../tools/lean/README.md#fleet-register) separately.
The correspondence of the explicit action guards to `reg_actions` is reviewed
and pinned against source changes. The production `step_with` link remains
the bounded graph check above. There is no unbounded proof of the production
implementation, compiler, persistence or credential assumptions.

Within Veil, `WriterIsAuthorizedTarget` ties the writer to the target of the
last winning permit attempt, even when competitors share its predecessor.
Every open permit is authorized, and `UnsettledWriter` proves that a writer
different from the incumbent has an open winner satisfying the register's
`settle_winner` conditions. This gives the two cases of `writer_node`.
`CurrentContinueAtWriter` requires every in-flight Continue matching the
current head pair to target that writer. A stale Continue can still name
an earlier writer, but its CAS cannot win.

## Adaptive Fleet closed worlds

Each module owns its safety, witness, fault and progress configurations.
A witness negates a reachable observation. A fault changes one rule and must
violate the named safety property. Neither run replaces a complete safety
exploration. The models use no symmetry, depth cut or state constraint.

| Module | Finite world and observation |
| --- | --- |
| [FleetTopology](FleetTopology.tla) | One ordered pair with pinned participants and fixed tenure. Reader alone or Reader and Origin share one context. A verified relay can promote a direct path. Two connection generations, two revisions, one helper restart, one launcher transfer, two challenges per boot, one delayed answer and one queued completion. Local ticks 0–6, lease 3, renewal from tick 1 after first send. |
| [FleetAdmission](FleetAdmission.tla) | Control and worker Catalogs each have two possible request IDs. Two reviewed plans per ID pair vary operation, role, predecessor and digest. Admission and commit each probe a single-field change to every discriminator. One placement, one client crash, one host crash and at most two pending replies. Logical effects are counted across both IDs for the same child. |
| [FleetEvidence](FleetEvidence.tla) | One controller and target, two witnesses, two windows. The second witness can share the first or target domain. Accumulate both legs and path changes over carriers R, S and unknown. An explicit timeout report differs from an absent report. Tenure and the disruption latch are fixed. Majority and thaw remain production obligations. |
| [FleetIssuer](FleetIssuer.tla) | Two controllers, observation window 2, two PUTs, zero crashes, two epochs and one challenge batch. FleetControl decides the beat and takeover. A separate three-holder Place register checks the old permit, stale source and acknowledged 175 through loss, readback and advance to 176. The control head never grants Place tenure. |

In topology, time can advance independently of cleanup. A delayed response
stays in its slot across ticks, challenge replacement or restart. Withdrawal
means local delivery. Non-delivery leaves the first-send bound in force.
The two revisions index complete roster and grant snapshots in this world.
The stream transfer, connection generation, boot nonce and challenge are
independent. Path IDs are unique within each connection. A failed direct
candidate cannot be recycled in that connection.

The single outstanding intent slot records a queued switch or a pending
result. A switch, refusal, wire write or no-effect decision precedes
`SendResult`, which only frees the slot. This fixture uses the original
intent alone. For an admitted write, the [transport oracle](../../core/programs/fleet_topology/oracle.hirsel)
matches both admission ID and intent within the issuing context and
connection generation. A retry can reuse the intent with a fresh ID.

Admission separates the durable `Reviewed` map and receipt
query from original `ChildResult` deliveries. The Catalog revision counts
immutable decisions, including refusals and conflicts. A pinned answer retains
its provenance when a delayed reply arrives. Placement requires two commitments. Issuer
uses a singleton digest list identified by the challenger, epoch and
snapshot version. The conditional head decision, observed result, durable
barrier, release attempt and receipt are separate actions. Time runs from
0 to 4 with a lease of 3 in that instance. Neither a lost commit reply nor
an unknown barrier permits signing.

[FleetProgress](FleetProgress.tla) checks a cyclic abstraction for each
module with one recurrent request and three remaining ticks per attempt.
Strong fairness covers work and delivery enabled repeatedly across attempts.
Weak fairness covers demand, timer service and eventual stabilization of
authority, capacity, controller and bucket. Every attempt resolves, and
stable demand reaches a usable result repeatedly. Omitting only delivery
fairness must produce a loop violating `Usable`. This gives no WAN time
bound and proves no refinement from the safety worlds or production code.

## Worker capacity

[FleetCredits](FleetCredits.tla) interleaves two independently reusable credits
on one worker run. Each can mint twice. Three budgets exercise simultaneous
holds, a single start and memory pressure. Restart and handoff withdraw all
offers together. Delayed desk frames carry the serial, owner epoch and session.
Child reports use the checkout generation and survive desk changes.

The worker debits only the increment over warm stock. A drained instance
returns to warm stock and storage stays charged until release. TLC recomputes
CPU, memory, storage and starts from custody after every step. Releasing with
an old generation must break `NoDoubleRefund`. Omitting the storage debit on
release must break `Conserved`.

## Adaptive Fleet inductive safety

These are abstract proofs over arbitrary identities and finite histories of
unbounded length. Logical epochs use natural numbers or fresh uninterpreted
identities. The topology projection below is independent of the extracted
register proof and assumes the durable claim interface it models.

| Cell | Result and boundary | Negative controls |
| --- | --- | --- |
| [FleetAuthority](FleetAuthority.lean) | `AuthorizedUse`, `RenewalBound` and `NoRevival` check a single recipient's authenticated snapshots, first-send deadline, withdrawal history and final use. The effect includes registration, send, frame acceptance or switch. Policy, pins and current tenure come from the owner. | Receipt-time anchor, retry reset, superseded reply, unchecked queued switch after withdrawal, old close of a replacement. |
| [FleetProjection](FleetProjection.lean) | `TransportPreservesWriter` projects arbitrary topology changes to ownership stutters and checks each winning conditional head transition. Only an authorized matching Permit can change writer. Transport receipts leave durable operations and acknowledgments unchanged. | An in-flight permit overtaken by a competing winner bypasses the predecessor check. |
| [FleetReceipts](FleetReceipts.lean) | `ReceiptUnique` proves distinct Catalog and child keys and distinct logical slots in the commit history, with exact immutable reviewed intents. Assumes atomic effect and receipt persistence. | Regenerate a child ID after reply loss and crash, then commit the same logical child twice. |
| [FleetCapacity](FleetCapacity.lean) | `ConservedCapacity` partitions a fixed fund and checks the transfer fold across crash and reconciliation. `ComponentwiseConservation` checks the incremental worker ledger against all rows for arbitrary resource dimensions. `NoDoubleRefund` proves uniqueness of returned holds, starts, live charges and retained charges per row. `DeskFence`, `StaleEpoch` and `StaleGeneration` cover turnover and late frames. | Replay a reconciled return after a crash. |
| [FleetEvidenceVeil](FleetEvidenceVeil.lean) | `FreshVotes` and `IndependentEvidence` check authenticated reports, current target and window, distinct domains and disjoint known dependencies. The owner supplies physical facts and the union of both legs across path changes. | Hosts-only assessment counts two reports sharing a dependency. |

For a single cell, pass its name to `fleet --module`. The pinned
Lean runner appends [FleetAudit](FleetAudit.lean) and requires each registered
theorem. The audit checks all local theorem dependencies against
`propext`, `Classical.choice` and `Quot.sound`. The plain Lean negatives
prove reachable counterexamples in the mutated relations. Veil reconstructs
the positive obligations and checks the mutated assessment separately.
Only the named counterexample with successful elaboration passes.

## Running

External tools live outside the repository (`~/.local/opt/fleet-formal` for TLC and CommunityModules
and a Veil checkout as the Exec policy's `veil` dir). `proofs/gate/check/host.hirsel` pins each: the
TLC and CommunityModules jars by SHA-256 and Veil by commit (`VEIL_REV`); `formal-proofs.yml`
fetches them, and `proofs/gate/check/README.md` defines the local `proofs_check`. Building Veil
from source on Linux also needs Clang and libc++ headers. Linux CI runs each module
as its own `proofs-tla` cell when its verification inputs change since the
tested base; Linux full runs every cell nightly.

```sh
hirsel test --all --libraries core core/programs/fleet_kernel
python3 tools/lean/check.py --hirsel "$(command -v hirsel)" --probe-fleet
python3 tools/lean/check.py --hirsel "$(command -v hirsel)" --check-fleet
proofs_check fleet                        # every check
proofs_check fleet --list                 # each check and its module
proofs_check fleet --module FleetControl
proofs_check fleet --module FleetTopology
VEIL_DIR=/tmp/ref-veil proofs_check fleet --module Veil
```

### Protocol traces from native tests

The [six Fleet laws](../../core/programs/fleet/proof_trace_laws.hirsel) emit
fresh observations directly. Capture them in one execution.

```sh
hirsel test core/programs/fleet --package-store core/vendor --frozen --all \
    --grant Stdout --grant Clock --grant Random --grant Tasks --grant Telemetry \
    --filter /laws/proof_trace_ --rerun -j 2 --test-timeout 300 \
    --test-outputs fleet.json.outputs --json >fleet.json
```

`proofs_check fleet --trace-only --trace-from-tests fleet.json` replays all six
worlds and their negative controls. It applies the rules below and refuses a
report that lacks a world.

Select each executed `hirsel.ai/fleet@1/laws/proof_trace_<suffix>` from
the successful report. Its stdout alternates `FLEET_TRACE <world> green `
and `FLEET_TRACE <world> red ` prefixes, each followed by one complete
JSON row. Preserve order within each stream. Both streams come from the
same execution and differ only in the indicated zero-based row's state.
The red index equals the number of rows matched before refusal. TLC must
close at depth **index + 1**. The green witness must reach
`TraceUnfinished` with exactly one initial state plus every row.

| Suffix | World | Trace configuration | Seed | Rows | Red index | Planted observation |
| --- | --- | --- | ---: | ---: | ---: | --- |
| credits | FleetCredits | TraceFleetCredits | 71 | 5 | 3 | Old withdrawal refunds the replacement hold |
| control | FleetControl | TraceFleetControl | 72 | 5 | 2 | Observer stall completes the election window |
| topology | FleetTopology | TraceFleetTopologyRenewals | 31 | 11 | 9 | Receipt time extends a lease |
| admission | FleetAdmission | TraceFleetAdmissionPin | 43 | 2 | 0 | A foreign invitation advances the Catalog |
| evidence | FleetEvidence | TraceFleetEvidenceTransit | 33 | 21 | 9 | The last route hides a shared relay |
| issuer | FleetIssuer | TraceFleetIssuerTenure | 35 | 4 | 2 | The successor loses an acknowledged value |

[Credits](TraceFleetCredits.tla) follows `compute.worker.step` through
two issues of one warm class, projecting available CPU, memory, scratch
bytes and starts. Warm metadata remains separately funded. Redemption,
concurrent classes, child exit and generation refunds remain outside this
capture. [Control](TraceFleetControl.tla) follows `fleet_control.elect` at
one millisecond per beat with zero jitter. Each reset includes its draw.
The last row observes contention before the conditional PUT. The election
and crash laws cover the subsequent bucket and process interleavings.

The other four configurations check ordered observations. Renewal runs
the boot-clock reducer without a live transport. Pin compares two
independently opened Catalogs with a fresh baseline, through the real
operator invitation transaction. It does not cover child admission or
deployment. Transit supplies known probe paths to the disruption observer.
It cannot establish physical path independence. Tenure uses simulated
bucket I/O and the production recovery path. It observes fencing and a
recovered cell, leaving signature issuance and barrier loss to the batch
laws. These finite samples establish no general implementation refinement
of the Lean inductions, fair progress or live network timing.

### Reducer observations

For the five Fleet laws with captured standard output, reproduce the input
rows from the directory passed to `hirsel test --all --test-outputs` and compare
them with the replay inputs. [observations](observations/observations.hirsel)
projects one law's stdout, given its seed, and refuses a record it cannot read
rather than completing it. Its laws pin one record of each kind to its row here.

```sh
for capture in "topology_sim/fleet_renewal_under_repeated_stalls renewals 31" \
    "topology_sim/fleet_control_stalls control-stall 32" "laws/disruption_transit_history transit 33" \
    "fleet_control/fleet_latch_and_outbox_survive_election takeover 34" \
    "laws/fleet_recovery_fences_the_source tenure 35"; do
    set -- $capture
    (cd proofs/fleet/observations && hirsel run . -- "$3") < "$outputs/hirsel.ai/fleet@1/$1.stdout" |
        diff -u "proofs/fleet/traces/$2.ndjson" - || exit 1
done
```

The `topology_observed_*` laws in `fleet_topology` check the typed observations
against the authority, service, dependency and batch oracles. The corresponding
TraceFleet configurations check the ordered captures in `--trace-only`.
Seeds 31–35 identify scenarios. They are independent of simulator draws.
Each row consumes one stdout record. Clock pairs preserve seconds and residual
nanoseconds. Decimal strings preserve both words of a Store or holder identity.
Digest aliases refer to the full hash on the preceding row. An unknown
decision has no observed barrier and permits zero signatures.

These projections check only what each reducer exposed. They advance the
trace cursor without inventing steps of the smaller finite worlds. For
example, losing a connection gives no evidence of guest loss, and a
confirmation gives no observation of a conditional head write. The
full-transition fixtures and their safety configurations run separately.

Admission captures 41–44 are independent. Scalars are local aliases
allocated by full value equality. The CLI child array contains Catalog,
request, operation, role, encoded predecessor, input digest and intent
digest. The issued marker covers the complete published file. Begin uses
the request and intent digest. Resume compares the returned child map
and records whether there were zero further submissions.

In the Catalog capture the first six fields use a fresh alias table.
StackQuery has its own connection and the original scoped key. Reconciled
contains the query connection, observed Store read version and bracketing
snapshot version as decimal strings. Delivered uses the original connection.
Both carry the full binding, verdict and scoped RequestRow receipt alias.
The one-child parent in the oracle supplies initial conditions only.
No Store version was observed by the CLI.

The pin and withdrawal captures compare Store versions and pending work
at the Catalog. The scope oracle uses a synthetic submission for each
principal. Neither experiment ran an installed deployment.
