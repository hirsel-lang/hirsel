# Fleet specifications and proofs

Verification artifacts for the Hirsel Fleet per-Place move-authorization protocol
(`docs/spec/fleet.md`, `core/programs/fleet`). The nightly laws stage replays the
fresh three-host SM1 capture. Run the bounded exploration and other proofs on demand
via `python3 proofs/fleet/check_proofs.py`.

## Artifacts

- [`register_model.hirsel`](../../core/programs/fleet_kernel/register_model.hirsel) is the
  executable abstract specification of FLT-2. The Cranelift law requires
  `std.model.explore` to return `Closed` at three nodes, four epochs and three in-flight
  claims. It checks all six FLT-2 invariants and witnesses each boundary label, including a
  Permit CAS winner while its competing Permit is still in flight. A negative control keeps
  the old ORIGIN epoch on a successful CAS and requires `OriginEpochMatchesHead` to fail.
- **`FleetControl.tla` + `FleetControl.cfg`**: Bounded TLA+ model of shared controller
  election (FLT-3): the observer window and its reset rule, the progress-conditioned Adopt
  CAS, beats racing the Adopt, lost replies and deposed writers. TLC checks that at most one
  controller acts per progress epoch, that a deposed controller's write never lands after its
  successor's, and that every Adopt replaces exactly the head its window watched.
  **`FleetControlWitness.cfg`** must reach a successful Adopt. **`FleetControlNegative.cfg`**
  checks the pair alone (`expect_progress = None`) and must violate only
  `AdoptReplacesWatchedHead`. The law `fleet_control_election_laws.hirsel` drives the
  same election loop against the S3 simulator.
- **`TraceFleetMove.tla` + `TraceFleetMove.cfg`**: TLC validates SM1 NDJSON traces, such as
  `sample_trace.ndjson` or traces exported from `std.sim.trace`.
- **`FleetMoveVeil.lean`**: Veil (Lean 4) all-`N`, unbounded-epoch inductive fencing proof over
  uninterpreted `type node`. `#check_invariants` discharges seven safety properties and six
  inductive invariants.

Hirsel and TLC cap the open permit set at two. Veil allows an unbounded open
permit set and checks fencing without relying on that cap.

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
hirsel test --libraries core --backend cranelift core/programs/fleet_kernel --filter register_model
python3 proofs/fleet/check_proofs.py                      # every check
python3 proofs/fleet/check_proofs.py --list               # each check and its module
python3 proofs/fleet/check_proofs.py --module TraceFleetMove
python3 proofs/fleet/check_proofs.py --module FleetControl
python3 proofs/fleet/check_proofs.py --module Veil
python3 proofs/fleet/check_proofs.py --trace-only --trace-from-tests tests.json
```
