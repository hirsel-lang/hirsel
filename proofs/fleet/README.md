# Fleet specifications and proofs

Verification artifacts for the Hirsel Fleet per-Place move-authorization protocol
(`docs/spec/fleet.md`, `core/programs/fleet`). Run the move laws with `hirsel test` and
the election model and Veil proof with `python3 proofs/fleet/check_proofs.py`.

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
  (`model_follow:action_disabled`) and grouped cleanly by `core/tools/vopr_failure_groups.py`.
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

The Lean extraction workflow requires `reg_step` to probe with zero refusals
and compiles the extracted reducer. The world model mechanically links
`step_with` to `reg_step` at its stated bounds. The link from `reg_step` to Veil
still relies on review. The proposed `reg_step_refines` theorem would map each
successful, enabled register step from a reachable state to a `next` step of
`FleetMoveVeil.relationalTransitionSystem` under a state projection.

Within Veil, `WriterIsAuthorizedTarget` ties the writer to the target of the
last winning permit attempt, even when competitors share its predecessor.
Every open permit is authorized, and `UnsettledWriter` proves that a writer
different from the incumbent has an open winner satisfying the register's
`settle_winner` conditions. This gives the two cases of `writer_node`.
`CurrentContinueAtWriter` requires every in-flight Continue matching the
current head pair to target that writer. A stale Continue can still name
an earlier writer, but its CAS cannot win.

## Running

External tools live outside the repository (`~/.local/opt/fleet-formal` for TLC and CommunityModules
and `/tmp/ref-veil` or `$VEIL_DIR` for Veil). `proofs/formal_tools.py` pins each: the TLC and
CommunityModules jars by SHA-256 and Veil by commit. `--fetch tlc veil` installs them.
Building Veil from source on Linux
also needs Clang and libc++ headers. Set `HIRSEL_VERDICT_CLI` to a verdict-capable
Hirsel executable to reuse matching TLC and Lean verdicts; `proofs/cells.py run`
also accepts `--hirsel`. Without a configured CLI, the checks run normally. Do
not share a local verdict store across CI trust tiers. Linux CI runs each module
as its own `proofs-tla` cell when its verification inputs change since the
tested base; Linux full runs every cell nightly.

```sh
hirsel test --libraries core --backend cranelift core/programs/fleet_kernel
python3 tools/lean/check.py --hirsel "$(command -v hirsel)" --probe-fleet
python3 tools/lean/check.py --hirsel "$(command -v hirsel)" --check-fleet
python3 proofs/fleet/check_proofs.py                      # every check
python3 proofs/fleet/check_proofs.py --list               # each check and its module
python3 proofs/fleet/check_proofs.py --module FleetControl
python3 proofs/fleet/check_proofs.py --module Veil
```
