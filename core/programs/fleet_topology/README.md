# Fleet topology simulation

This test package supplies the scheduler, observer and independent oracles
for the Fleet simulator. Its task-based tests create their own clocks,
network and filesystems. The property generator and future faults stay
outside the inputs passed to a reducer.

## Run and replay

From a clean source checkout, use the matching kit's executable. Save stdout
even on a failing exit. The caller supplies both lowercase pins. The simulator
checks their syntax and records them without reading Git or the kit itself.

```sh
source_revision=$(git rev-parse HEAD)
kit_sha256=$(sha256sum "$KIT/hirsel" | cut -d' ' -f1)
script='Script(73, [[], [0, 9]])'
"$KIT/hirsel" fleet sim core/programs/fleet --libraries core \
  --script "Topology($source_revision, $kit_sha256, $script)" > receipt.json
```

Use the same pins and replace `script` with the receipt's `original`,
`rejected` or `smallest` string for replay. In corpus version 1 the six
streams in order are demand (0), network (1), disk (2), scheduling (3),
contact/transit (4) and clock (5). Each stream supplies at most two explicit
u64 words in this bounded scenario. Omitted streams start empty. A numeric
seed supplies the rest of each stream, while `quiet` supplies zeros.
The topology scenario has a fixed world and rejects scale and placement flags.

The receipt keeps the initial state, configuration, directed UDP sends and
arrivals, clock samples, renewal deadlines, control service times and armed
and observed fault counts. Count directed links from actual receives.
The separate 40-pair census uses synthetic connection observations. Neither
number measures allocations in the 50- or 1,000-host scale scenarios.

The scale receipt (`hirsel fleet sim --hosts N --json`) reports `allocations`
from every kernel transition of every simulated Place. Slots are (node, Place)
units from the controller's slot producer: `spent` for the incumbent and
`reserved` for each open permit target. Permits, outbox and settled entries are
rows in per-Place kernel state. `peak` and `steady` record each field's maximum
separately, over the whole run and over the steady move rounds. `settled` is
the final state. The run fails if the running totals disagree with a direct
scan of every Place or with an independent replay of the slot deltas. The
scenario configures no slot capacity and opens no links, so the receipt
reports no capacity, connection or byte counts.

The election trace freezes each observed provider prefix before and after
the simulated filesystem decision and channel delivery. A refusal has its
own boundary with zero writes. Every cut must recur with the same identity,
time and complete ordered trace under quiet, 41 and 97 tails. These twelve
runs replay the reducer scenario. The transport probes and disk power cut
are separate provider checks. The simulated attempt file does not establish
a production Store fence.

Run focused laws from the repository root with, for example,

```sh
hirsel test --all core/programs/fleet_topology --libraries core --filter topology_interleavings
hirsel test --all core/programs/fleet --libraries core --filter topology_shrink_outrun
```

The latter checks the broken reducer, its serialized failure and the same
script on the real reducer. The pinned regression is
`Script(quiet, [[], [], [9223372036854775808], [], [], []])`.

## Connecting another reducer

The [trace envelope](replay.hirsel) wraps the producer's typed event, action
and state. Keep identifiers opaque, collision-free within the snapshot, and
free of invitation bytes, secrets and application data.

* `Input[E]` carries policy and snapshot revisions, local boot ns, optional
  draw, correlation, role and event. Keep the election attempt tuple separate
  from each draw or claim's correlation.
* `Decision[A,S]` carries ordered intents and reasons, next deadline and state.
  Feed the same input to preview, execution and the independent expectation.
* `Observation[S,A]` records state, reasons, deadline, independently observed
  effects, receipt, durable effect count, dependencies and charges by leg.
  Record no-effect and refusal rows. Result delivery gets its own row.
* `PlacementDecision` compares the request and Place identity, revisions,
  demand window, boot time, exact candidate page and verdict. Preview has
  zero effects. Pass the original chosen record to
  [live.scheduler_decision](../fleet/placement_evidence.hirsel) for reconciliation.
  Intern full candidate pages separately from refusal reasons and plan digests.
  A replay has no new page.
* [Authority and admission](oracle.hirsel) check complete observations at use.
  Within one context and connection generation, join `WriteAdmitted` by
  `(id, intent)`. Match the intent at issue and the admission ID and full
  scope on `LegWrite`. Advance the serial for each admission, including retries.
  Match a later `SendResult` on both fields. An unsent refusal has no admission.
  Supply the ordered datagram lengths, address and independent charge at issue.
  Only the accepted prefix counts as written. Even a failed write with zero
  accepted datagrams consumes the full attempted charge.
  Match the queued nomination and its terminal event on all five fields.
  A refusal has no admission. Join a switch to an associated admission by
  context, session, connection generation and path generation. Use that
  admission to correlate the leg and result. A loss reports only context
  and the two generations from this tuple.
  Capture the generation from the actual effect. A late send result cannot
  supply a missing synchronous admission or prove how many bytes crossed a leg.
  For Catalog admission, pass the reviewed parent independently of the ordered
  rows. `Persisted` publishes that parent and its child map before `Submitted`.
  After `Restarted`, supply `Reconciled` with the Catalog revision and the full
  result under the original key, including absence or refusal. Keep `Delivered`
  separate even for matching late replies. Receipt aliases are scoped by Catalog.
* The [worker credit checks](pool_laws.hirsel) and
  [placement recovery checks](../fleet/topology_placement_laws.hirsel) consume
  the shared Compute pool codec. The controller fixture checks both the exact
  per-Place slot deltas and the balances after reopening the controller.
  Supply initial funding independently and retain the observer across crashes.
  [Offline cost](efficiency.hirsel) sees future inputs only to compute a lower
  bound. It counts refusals and deadline misses.

The bounded race controls, unsupported-format probes and synthetic recovery
vectors test the observer itself. Production correspondence requires each
owner's actual decision and effect observations.
