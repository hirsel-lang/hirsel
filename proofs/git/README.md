# Git safety checks

Run from the repository root with the toolchain pinned in `tools/lean` and
the TLC jar used by [the formal checks](../gate/check/README.md).

```sh
lean +"$(cat tools/lean/lean-toolchain)" -DwarningAsError=true proofs/git/TreeEdit.lean
lean +"$(cat tools/lean/lean-toolchain)" -DwarningAsError=true proofs/git/Delta.lean
cd proofs/git
java -cp ~/.local/opt/fleet-formal/tla2tools-1.8.0.jar tlc2.TLC -workers 2 -noGenerateSpecTE -config Publication.cfg Publication.tla
```

`Git.Delta.Apply` relates the entire input to a sequence of instructions
and the emitted bytes. The two size fields each have 64 bits available.
`prefixBound` proves that every accepted prefix stays within the target,
each copy is complete, and both input consumption and output growth bound
instruction count. `applied` includes the headers and caller's cap on both base and output.
The model uses natural numbers and the same remaining-length checks as a
bounded implementation. It assumes the input and base fit in memory.

`Git.untouchedBatch` compares the whole subtree, including its mode and
ID, at any path incomparable by component prefix with every edit. Rebuilding
may prune empty directories. The ID width and parent calculation are
arbitrary. The proof assumes a validated tree and applicable edits. Neither
Lean development establishes a refinement from the executable.

## One loose proposal ref

Two writers A and B have distinct intended commits and both expect the
base, or A expects a stale ID. The initial lock is absent or foreign.
Persisting a commit covers its entire object closure. Rename replaces the
whole ref and releases the lock. File sync protects the bytes and parent
sync protects the name. An unsynced rename may survive or disappear.
The check allows one process interruption and one power loss in either
order, including loss of a reply. A rollback can recover the lock creation without its rename.
An orphaned lock can block all progress.
A retry reacquires the lock before comparing IDs. If it sees its own
commit it releases the lock and syncs the parent before success.
The old ID permits another attempt and a different ID means conflict.

The four initial states reach 929 distinct states at depth 19.
The model checks safety only. It excludes unrelated ref mutations,
change-away-and-back detection, object collection and multi-ref updates.
The durability assumptions require separate filesystem checks.

### Counterexamples

Substitute each `Publication<guard>Negative.cfg` in the TLC command.
Each check must exit 12 with the named invariant violation. These are
action traces from TLC. Unless specified, start unlocked with both writers
expecting base. Actions belong to A unless prefixed with B.
`stage` abbreviates Persist, Acquire, Check, Write, SyncFile in order.
A disabled operation keeps its place in the trace and omits its effect.

| Guard | Trace | Violation |
|---|---|---|
| Objects | stage, Rename | Reachable. A is visible before its objects exist. |
| Exclusive | Foreign lock present. stage, B.Persist, B.Acquire, B.Check, Rename, B.Write, B.SyncFile, B.Rename | Conditional. Both passed the check against base and B replaced A. |
| Expected | A expects old. stage, Rename | Conditional. A replaced base despite its stale expectation. |
| Atomic | stage, Rename | Intact. Readers see a partial ref. |
| File | stage, Rename, PowerLoss keeping A's name | Intact. The file contents are lost. |
| Parent | stage, Rename, SyncParent, Reply | Acknowledged. Base is still the durable ref. |
| Recovery | stage, Rename, Interrupt, Acquire, Reconcile, SyncParent, Reply | Acknowledged. Seeing A after restart did not make it durable. |
| Blind | stage, Rename, PowerLoss keeping A, Acquire, Check | Reconciled. Repeating the conditional write reported a conflict with A's own commit. |

## Filesystem replay

Run the schedules on isolated `std.sim.fs` mounts with a Tasks grant.
The loose SHA-1 and SHA-256 fixtures contain a commit, tree and blob per
proposal. The laws call `git_core.repository.write` and `publish`, recording
the rename and directory sync on an uninterrupted mount. They stop fresh
mounts at those boundaries and check the recovered ref, lock, commits, tree
entries and blob contents through the Git reader. Recovery covers retry,
conflict, orphaned locks and another power loss after `Already`. The delta laws
read both inputs from the mount and call `git_core.delta.apply`. They check every
truncation of two encodings of the same copy, the last legal source byte,
size overflow, and exact output at one instruction per byte.

```sh
HIRSEL_MAX_JOBS=2 hirsel test proofs/git/replay --all -j 2 --test-timeout 300 --grant Tasks --filter local/git_replay@0/publication/
```

The subtree law runs in the workspace package on temporary directories.
It records directory and file entries before a batch of edits, then compares
their modes and IDs in the overlay and after reopening each persisted tree.
The watched and pruned sibling names share a non-UTF-8 byte prefix.

```sh
HIRSEL_MAX_JOBS=2 hirsel test compiler/hirsel-git-workspace --all -j 2 --test-timeout 300 --grant Fs --exact hirsel.ai/git_workspace@1/workspace/untouched_subtree_ids
```
