# Runner models

Model-checked specifications of the Runner head's output gate over group commit
(`core/programs/runner/RUNNER-SPEC.md` H1–H4, V2–V4, §3.1 "Head work"; STORE-SPEC §3.3), of the
call-credit controller (§3.1 "Call credit"), of receive windows on one multiplexed connection and
of the multi-store snapshot protocol. They are opt-in, not part of pre-push:

```sh
proofs_check runner   # about 8 minutes on 8 workers; proofs/gate/check/README.md defines proofs_check
```

TLC is the TLA+ `tla2tools.jar` built from tlaplus 5073dc59 plus `CommunityModules-deps.jar` under `~/.local/opt/fleet-formal`
(or `$FORMAL_TOOLS`), as for `proofs/store`; nothing is vendored here. `proofs/gate/check/host.hirsel`
pins both by sha256 (`formal-proofs.yml` fetches them). `--module RunnerGate`, `--module RunnerCredit`, `--module RunnerWindow`, `--module RunnerRelay` or `--module RunnerCutGroup`
runs one module's checks. Linux CI runs each `proofs-tla` cell (`proofs/gate`) when its verification
inputs change since the tested base; Linux full runs all cells nightly.

**Standing rule.** A RUNNER-SPEC revision that touches the head's groups, the seal, the release of
a group or the delivery of a commitless answer updates `RunnerGate.tla` to the new text and passes
`proofs_check runner` before an implementation lane starts. A revision of §3.1 "Call credit" (the grant
bounds, shares, FIFO eligibility, reclaim, restoration, forfeit or WindowRefused) does the same for
`RunnerCredit.tla`.

## What it checks

`RunnerGate.tla` is the head, the Directory writer at write depth one, the device and a client that
sends its current stream position again until it has a reply. The journal is a sequence of commit
records with no group boundary in it. A crash keeps any prefix of the records up to the end of the
write in flight.

| Action | Rule |
|---|---|
| `Execute(s, p)` | H2: a fresh position commits its effect and reply as one record; a send of the worker's position joins it and is owed its own row (H1, V2); a send at or below the latest position is answered without a commit, carrying `seen` (V3). |
| `Seal` | H3: with no write in flight the head hands every unsealed record to the writer and closes its group. A write in flight is the only delay. |
| `Cap(k)` | The byte cap hands a proper prefix of the open group's records to an idle writer. The group stays open. |
| `Close` | The group closes while a write is in flight (an event boundary). |
| `WriteDone` | The write is on the device and the writer is idle; its cumulative acknowledgement is queued for the head. |
| `Ack` | The head takes a queued acknowledgement (any one, dropping those before it). |
| `Release` | The oldest closed group leaves once the acknowledgement covers its newest commit. |
| `Crash`, `Reopen` | The process ends with its inbox and groups; the head restarts from the recovered prefix (H4). |
| `Resend`, `Advance` | The client's retry and its move to the next position after a reply. |

| Invariant | Meaning |
|---|---|
| `NoByteBeforeDurable` | No reply to a commit leaves before the device holds that commit (G1). |
| `CommitlessAfterSeen` | No commitless answer leaves before the device holds its `seen` (V3). |
| `ReleaseInCommitOrder` | Within one open, rows leave in the order of the commits they depend on (V4). |
| `AtMostOnceEffect` | A recovered history holds one stream position's effect at most once. |
| `DuplicateEqualsStored` | Every reply a client is given for one position is the same reply, across joins, duplicates, resends and reopens. |

`mutants.txt` lists the seeded one-rule mutants and the invariant that must catch each: a release
at the seal, a commitless answer sent at once, and an acknowledgement of a group's first commit
taken to cover the group. The witnesses (`NoJoinReleased`, `NoCommitlessHeld`, `NoSplitGroup`,
`NoRunAhead`, `NoRecoveredDuplicate`) must each be violated, so the join, the held commitless
answer, the group spanning two writes, the group closed during a write and the duplicate after a
reopen all occur within the bound.

## Bounds and limits

Two streams of two positions, six sends, one crash: 724,931 distinct states. The model has no
request digest, deadline or session: `RequestMismatch`, `Abandoned` and per-session spans are
outside it and stay with the laws (RUNNER-SPEC §8, L61 and `runner_owner_laws`). The durable
format and recovery are STORE-SPEC §3.4's and are `proofs/store/models/journal.hirsel`'s job, whose
`commit` and `group` families take a commit made during a write and sealed at its completion.

## Gate trace

`TraceRunnerGate.tla` checks the head itself against `RunnerGate`, row by row, the way
`proofs/store/TraceStoreRetention.tla` checks the Store. `test_runner_gate_trace`
(`core/programs/runner/runner-gate-trace-law.hirsel`) runs the real head over a Directory Store on
the simulated file system, with two streams, joins, duplicate and crossed resends, commitless
answers, byte caps, crashes and reopens, and prints one NDJSON row per head transition: `resend`,
`advance`, `execute` (fresh, join or commitless, held or at once), `seal`, `close`, `write_done`
(the acknowledgement the head took), `release`, `crash` and `reopen`. Rows hold observations only;
whether the head may seal, release or answer is the model's decision. `WriteDone` and `Cap` are
not observed and run between rows; a byte cap shows as an acknowledgement inside a group.

The [fresh RunnerGate check](../gate/check/README.md#fresh-store-and-runner-traces)
starts with a scheduled pair of commits and a joined resend. It observes the
first ticket's acknowledgement while the second is still owed. A duplicate
then leaves immediately and the same duplicate waits behind a fresh commit.
The law asserts both the split acknowledgement and the held answer before
continuing the seeded crash walk. The checker verifies the observations
independently and rejects a conforming trace that misses a required witness.

`proofs_check runner --module RunnerGate --trace-only` replays the archived
158-row `traces/runner-gate-trace-green.ndjson`. Both checks require TLC to
refuse `traces/runner-gate-trace-release-at-seal.ndjson` at row 26. The
`release_at_seal` mutant hands every held group to the publisher at the seal.
Every run also moves one release of its own trace ahead of the `write_done` that
lets it go, and TLC must refuse the trace at that release.

The last row holds `total`, the number of rows, and the checker refuses a trace
that lost a row before it runs TLC. The model leaves `WriteDone` and `Cap`
unobserved, so TLC alone would accept some traces with a row missing.

## Call credit

`RunnerCredit.tla` is the session task of one place over three connections (two of Caller 1, one of
Caller 2), each with its client and its Front Bound. An amount is a pair of calls and bytes, and its
backing is ρ(n, B) = n·Sig + 2B. The session task handles one event per atomic step: it applies the
event, recomputes the max-min shares by Caller and then by connection, keeps the place-wide FIFO of
heads that need credit, raises grants in FIFO order and then ordinary raises, stopping at the first
blocked head, plans reclaim for the oldest head and publishes each connection's latest `Credit`
(grant and advertised share). The code it follows is `runner-wire-credit.hirsel` (`credit_shares`,
`credit_raises`, `credit_reclaim_room`).

| Action | Rule |
|---|---|
| `SendItem(c)` | The SDK sends a head its credit covers at once (L73). |
| `SendWindow(c)` | A Window reports the current Want and, unless the head fits, forfeits unused credit above the advertised share. A `Rogue` client never forfeits. A `Givers` client (the bare connection) forfeits all unused credit its head does not need. |
| `Arrive(c)` | The session task takes the next Call or Window in stream order. A Window whose head is above `max` is refused and its Want counts as none (WindowRefused). |
| `Return(c)` | An item's credit returns. A `Stalled` connection returns nothing before its session ends. |
| `InstallBound(c)`, `Deliver(c)` | The Front installs the Bound before the Credit it precedes; the client accepts a Credit only when neither count decreases. |
| `Abandon(c)`, `TakeRefusal(c)` | The application drops its queue, or takes the refusal of its head. |
| `Close(c)`, `Expire(c)`, `WriteDeadline(c)` | The client closes; the forfeit timer ends a session that kept excess; a stalled socket's write deadline ends it. |
| `Withdraw(c)` | §3.1 "Idle floor": a holder with no call outstanding loses its floor; its share falls by F and its client forfeits F as excess. A Window that leaves a holder less than F unused releases its floor in `Arrive`. |

Every action except `Abandon` and `Close` is weakly fair.

| Property | Meaning |
|---|---|
| `OldestServed` | The oldest waiting head is eventually covered in full, refused or its demand ends (temporal, under fairness). |
| `Settled` | No head waits in a state where no fair action is enabled. The state graph has no cycle (every step shrinks a queue, raises a monotone count, takes a message or ends a session), so every fair behaviour ends in such a state and `Settled` is `OldestServed` checked at safety speed. |
| `NoBypass` | No step raises a connection younger than the oldest head it leaves waiting. |
| `ShareRestored` | Once no head waits, every delivered share is the connection's fair share again. |
| `Accounting` | A, R ≤ G; R plus pending items equals A (G after the session ends); S ≤ Bound ≤ G; the client's seen grant ≤ G; the session task's A plus messages in transit equals S. |
| `Bounds` | Σ O_c within the place window, each Caller's outstanding calls within S_u, Σ ρ(O_c) ≤ min(pool, ρ(W)) and ρ(O_c) within the session ceiling (§3.1 "Peak charged bytes with a stalled reader"). |
| `FloorAccounting` | At most N_floor floors, each held by a live connection that is not also queued for one. |
| `FloorKept` | Every share published to a holder, reclaim reductions included, keeps F, and so does the share it last accepted: an idle holder never forfeits its floor. |
| `FloorFunded` | Once every fair action has run, each holder can send an item of f bytes at once: its spent floor was refilled and it kept it. |

Mutants (`mutants.txt`): raises that run the youngest FIFO waiter first (caught by `NoBypass`), no
reclaim for the oldest head (`Settled`), and a cut share kept after the head fits
(`ShareRestored`), a floor left out of the advertised share, reclaim that takes a holder's floor
(both `FloorKept`) and a floor refilled only when the spending call returns (`FloorFunded`). The
witnesses `NoReclaim`, `NoGrantAboveShare`, `NoRefusal` and `NoTimer` must each be violated, so a
reclaim reduction, a one-item grant above share, a WindowRefused and a running forfeit timer all
occur within the bound. On the floor bounds `NoFloor`, `NoFloorQueue`, `NoFloorRefill`,
`NoWithdraw` and `NoGiveBack` must be violated too, so an admitted floor, a connection queued for
one, a refill while the spending call is outstanding, a withdrawal and a giver's release all occur.

### Bounds and limits

Every bound has three connections, two of Caller 1 and one of Caller 2, a place window of 3 calls
and 4 bytes, S_P = 3, S_u = 2, σ = 1, a pool of 9, a session ceiling of 7 and a frame allowance of
8, so `max` is 3 bytes and the third connection's 4-byte item is refused. With f = 1 that window
admits N_floor = 1 floor, and the first three bounds' pool of 9 cannot back it beside one largest
item, so they run with no floor. The floor bounds raise the pool to 10, which funds exactly one, so
the second connection queues for it.

| Bound | Queues | Checks | Distinct states |
|---|---|---|---|
| `credit` | `<<1, 3>>`, `<<3>>`, `<<4>>` | every invariant, `Settled`, the mutants and witnesses | 301,169 |
| `credit-live` | `<<2>>`, `<<3>>`, `<<4>>` | every invariant and `OldestServed` under fairness | 61,963 |
| `credit-adverse` | as `credit`, connection 1 `Stalled`, connection 2 `Rogue` | every invariant and `Settled` | 57,475 |
| `credit-floor` | two connections, one per Caller: `<<1, 1>>`, `<<3>>`; pool 10, f = 1 | every invariant, `Settled`, the floor mutants and witnesses | 500,081 |
| `credit-giver` | as `credit-floor`, connection 1 a giver | every invariant and `Settled` | 632,048 |

`OldestServed` runs only on `credit-live`: TLC's liveness checking is about 25 times slower than
safety here, and `credit` would take about 40 minutes. A full run at the earlier bound with two
items on connections 1 and 3 (`<<2, 1>>`, `<<3>>`, `<<4, 1>>`) passed safety to 8.1 million distinct
states in 25 minutes without completing. One item per connection cannot need reclaim (a waiter never
holds credit it cannot spend), which is why `skip_reclaim` is checked on `credit`.

Gaps in §3.1 and where the model follows the code:

- §3.1 does not order ordinary raises against FIFO heads. The model, like `credit_raises`, raises
  every FIFO head first.
- §3.1 and `credit_reclaim_room` plan no reclaim when the head's own session ceiling blocks it. Unused
  credit of the wrong shape held by the head itself (calls without bytes) then waits for a return or
  a forfeit; a client that forfeits per §3.1 makes progress, which `OldestServed` checks.
- "Send the restoration before advertising a reduction for another head" is subsumed: a Credit is a
  latest-value slot, so the restoration and a later reduction are never both pending.
- §3.1 withdraws a floor only while a connection queues for one and its holder has been idle for
  the reclaim delay. The model's `Withdraw` needs neither, so it checks a superset of the code's
  withdrawals.
- Not modelled: per-connection σ (one Sig for all), fixed pool and session charges, the reply-max
  refund, epochs and reconnect, the head inbox and Store admission, and multi-item Calls.

## Receive windows

`RunnerWindow.tla` and `WindowCredit.lean` follow `consumed`, `credit_conn`, `credit_stream`,
`conn_credit_due` and `write_credit` in `h2.engine`, and the Front's rule that a stream's place
returns only when its handler's work ends (`runner-front-h2.hirsel`). A byte is charged to both
windows when it arrives, is held until its reader takes it, is then owed, and goes back in a
WINDOW_UPDATE. Advertised credit is never withdrawn.

Lean covers every window size and history of one window:

| Theorem | Meaning |
|---|---|
| `conserved`, `memory_bounded` | Open, undelivered, held and owed bytes always add up to the window, so the application never holds more. |
| `credited_once`, `never_revoked` | Every advertised byte is spent or still open, and the total only grows. |
| `flush_settles`, `half_of_the_rest_is_open` | After a flush the peer may send at least half of what no reader holds. |
| `no_zero_window_deadlock` | So the peer is never left without credit while a reader has room. |
| `fixed_threshold_deadlocks` | Waiting for half the window instead can leave it with none. |
| `stopped_readers_leave_room`, `runner_three_stopped` | Stopped readers whose stream windows leave part of the connection's cannot stop the rest. At Runner's limits, three leave 32,768 bytes open. |

The model adds what one window cannot show: delayed credit, resets and cancels with bytes under way,
a reused slot and the limit on handlers.

| Bound | World | Distinct states |
|---|---|---|
| `window` | three streams, two at a time, the first never read | 91,993 |
| `window-fault` | two streams, one at a time, one reset or cancel | 36,759 |
| `window-split` | two stream windows that fill the connection's, as in a protocol that has no connection window | 23,589 |
| `window-whole` | a stopped stream whose window is the connection's | 3,474 |

`Conserved`, `StreamConserved`, `WithinWindows` and `WorkBounded` are safety. `Served` says every
stream with a reader ends. It assumes the wire delivers both ways, those readers read, a handler
returns once its stream is over, and due credit is written. `Served` must fail in `window-whole`: no
credit rule helps once one stream may hold the whole connection window.

Neither covers frame boundaries, padding thresholds, priorities, the output budget or the cost of a
WINDOW_UPDATE.

## Multi-store snapshots

The `runner-RunnerCutGroup` cell checks the Chandy–Lamport protocol in
`runner-cut-group.hirsel`, `runner-cut-member.hirsel` and `runner-cut-slot.hirsel`.
Run the cell locally from the checkout root with the helper in
`proofs/gate/check/README.md` and the Lean version pinned by the repository.

```sh
proofs_check runner --module RunnerCutGroup --workers 2
lean +"$(cat tools/lean/lean-toolchain)" -DwarningAsError=true proofs/runner/CutGroupConservation.lean
```

### TLC bounds and safety

`RunnerCutGroup.tla` explores two projections from empty state. One races five
owner IDs at counters 1 and 2 through a member with four non-evicting slots.
A foreign marker can raise a fence while another wave is active. A higher
counter from the same owner can supersede an unfinished wave. The other
projection follows a seven-token transfer on one ordered link, two owner
attempts, a competing root and an optional intermediate hub. A child borrows
the parent's entire epoch. A receiver can cut by request, marker or stamped
delivery. The marker cannot overtake the pre-cut prefix.

| Check | Failure it detects |
|---|---|
| `CausalCut` | A post-cut delivery leaks into the snapshot, or the two balances and channel log lose or duplicate the transfer. |
| `SingleOpen`, `Watermarks` | Two waves record at a member or hub, a fifth owner displaces a slot, or a remembered counter regresses or reopens. |
| `AtomicCAS`, `NestedEpoch` | An install lacks a seal, a stale clear loses a successor, or a sealed child belongs to another epoch. |
| `Recovery`, `CleanAbandon` | The next counter rewinds, a volatile timer outlives its wave, an acknowledged recovery leaves that member recording, or an abandoned wave installs. |

An owner crash may occur in either phase. `Clear` and `Abandon` can occur
separately, including a lost notification. `RecoverOwner` models a successful
clear and notification together. Member restart discards open work and its
timer, retaining the durable fences. Deadlines are nondeterministic expiry
events. The model assumes atomic durable Store transactions and abstracts
away the clock value, transport bytes, roster digest, resource limits and
resolution retries. These are safety checks, with no fairness or eventual
completion claim.

The baseline closes at 64,950 generated and 17,222 distinct states. The checker
requires each of the eleven cut mutants in `mutants.txt` to violate its named
invariant. Four witnesses reach a nested installation with an in-flight debit,
a forced cut followed by install, refusal of a fifth owner, and an installation
after recovery of a sealed predecessor.

### Implementation observations

`runner-cut-group-trace-law.hirsel` uses Memory Stores and the runner law's
version resolver. The exchange tests run `cut_group_with` and read back installed
rows, member snapshots and channel logs. The recovery test opens a real owner
row, invokes `cut_owner_recover` and tries a stale CAS. It simulates interruption
at the API boundary. No process or disk crash is injected.

| Trace suffix | Observations | Rows | TLC states |
|---|---|---:|---:|
| `green` | A debit arrives after the receiver cut and before the marker. The installed snapshot holds 93 + 50 + 7. | 8 | 10 |
| `force` | The stamp forces the snapshot before delivery. The live receiver holds 57, the snapshot holds 50 and the log is empty. | 6 | 8 |
| `recovery` | A rival is busy, the abandoned counter stays fenced and its clear fails against counter 2. | 7 | 8 |

`TraceRunnerCutGroup.tla` requires each row to enable a matching transition.
The unobserved seal adds one step before install. The checker also requires a
closed search at the full replay depth.

#### Check a recorded run

On Linux x86-64 these three tests can be [recorded](../../docs/recording.md). The tape
holds what the host answered, not the rows. A replay computes the rows again, and
`--outputs` keeps them only if the whole replay matches the tape.

```sh
set -e
mkdir -p target/proofs-gate
run=$(mktemp -d target/proofs-gate/cut.XXXXXXXX)
export HIRSEL_REPLAY_STATE=$PWD/$run/state
for name in green force recovery; do
  hirsel test core/programs/runner --package-store core/vendor --frozen --all -j 2 \
    --exact runner@1/runner/cut_group_trace_$name --grant Stdout --record $run/$name.tape
  hirsel tape replay $run/$name.tape --outputs $run/$name
  cmp $run/$name/stdout proofs/runner/traces/runner-cut-group-trace-$name.ndjson
  proofs_check runner --module RunnerCutGroup --trace-only --trace $run/$name/stdout
done
```

The replay exits 1 and leaves no output directory for an altered tape: `Damaged` when
a block fails its check, `Diverged` when the block is intact but the program does
something else. The proofs workflow records and replays the three tests, requires the
committed rows byte for byte and then checks those.

The last row holds `total`, the number of rows, and the checker refuses a trace
that lost one before it runs TLC. Each run also alters its own trace: an install
moves ahead of the receiver's completed cut, or the recovery trace's stale clear is
marked as applied. TLC must refuse exactly the altered row.

### Lean induction

`CutGroupConservation.lean` checks arbitrary finite histories. On each FIFO
link, `prefixAccounting` partitions the sent prefix into the receiver snapshot,
the ordered log and the pending suffix. At closure `causalCut` removes the
empty suffix. Equality of message lists preserves identity, order and
multiplicity. `oneEpoch` and `nestedCut` lift the check through arbitrary hub
trees. Given a roster containing each of K leaves once and the local debit
and credit rule, `conservation` sums every inbound log exactly once.

For arbitrary natural counters and owner IDs, `fourSlots`, `singleOpen`,
`competingRoot`, `monotone`, `fenced` and `restartFence` cover admission,
competing stamps and any number of restarts. These results concern admitted
waves. They do not relax the implementation's 64-leaf or depth-four limits.
Lean prints dependencies and rejects local axioms or theorem dependencies
outside `propext`, `Classical.choice` and `Quot.sound`.

## Wicket

`tools/perf/portable/wicket` is a measured message multiplexer, not a Runner transport.

`WicketCredit.lean` proves its receive budget for any number of slots and steps. Bytes sent and
not yet read never pass the slots' own shares and the pool, however late or often a grant is
heard and however slots are reused.

`WicketClose.tla` checks how streams end between two finite ends, `proofs_check runner --module
WicketClose`. Three streams share two slots, and the reader of the first never reads or stops.

| Law | Meaning |
|---|---|
| `Bounded` | Lent and unread bytes stay inside the budget, and streams inside the slots. |
| `Named` | A frame on the wire always names a stream its reader still knows. |
| `Whole` | A finished stream arrived whole. |
| `Ends` | Every stream but the stuck reader's ends at both sides (temporal, under fairness). |

The witnesses are a grant and a stop that arrive after their stream ended, and a slot reused
beside the stuck reader.

## HTTP relay

`RunnerRelay.tla` models HTTP B-8 with three send slots, two position slots and the
last available head slot. Four calls include two equal Stream attempts. A session
can always offer another batch. The workload can renew when the previous generation
settles. A disconnected waiter can disappear before a post, a deadline can fire on
either side of it, and loss refuses pending calls while forwarded calls settle.
An answer means one terminal disposition, including discard on a closed receiver.

`Bounded`, `AnsweredOnce` and `SafeStart` check charging, conservation and live
representatives. `Progress` requires each accepted call to settle and the session
to keep making progress while the head remains available. Sweeping and completing
accepted batches are weakly fair. Admission is strongly fair for each producer
that can repeatedly use an open slot. A scheduler that always lets the other
producer take every free slot does not meet that assumption.
