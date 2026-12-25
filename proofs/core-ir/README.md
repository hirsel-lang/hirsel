# CoreIR ownership soundness

A Lean 4 model of a place-based ownership analysis over CoreIR-shaped bodies, and a proof
that a body it accepts drops no place twice (R1), uses no place after its drop (R2), drops
no `view` parameter's place (R3), neither uses nor drops a view after its anchor is
dropped or rewritten (OWN-20), gives up no heap block twice (consume), gives up no block
through a pointer that owns none (forge), walks no pointer into a block given up or a slot
whose storage ended (stale), and sees no element of an owning carrier while it holds no
value (ledger), on any path. The model has joins: a pointer block parameter that stands
for a different place on each incoming edge, as a `match` lowers to. The theorem has no
hypothesis besides acceptance.

The model was written from an earlier Rust CoreIR analysis. That analysis no longer ships.
The shipping compiler checks ownership with the source-level move checker
`compiler/hirsel-compiler/check_moves.hirsel` and lowers through `native.bodies`; neither
computes the model's tables. "Shipping compiler and model" below says what links them.

## Running

```sh
proofs_check lean core-ir   # proofs/gate/check/README.md defines proofs_check
```

Every run is an uncached Lake build (`--no-cache --wfail`)<!-- doc-ref: external -->.

The `proofs` job of `.github/workflows/linux-ci.yml` runs this build in every tier M run: on
pull requests to `main`, on `main` when the `tools/ci/cli cadence` host timer dispatches it,
and on manual dispatch. A push to `main` does not start a run.

Lean `v4.35.0` (`lean-toolchain`), core library only. The build fails on any error or
warning (`warningAsError` in `lakefile.toml`), `sorry`, or change in the axioms a theorem
rests on (`#guard_msgs` over `#print axioms` in `OwnSoundness.lean`). It also fails if a
theorem of "What is proved" is removed or its statement changes (`OwnSoundness/Statements.lean`). No file declares an axiom or uses `native_decide`.

| Module | Holds |
|---|---|
| `OwnSoundness.lean` | What is proved, and the axioms each theorem rests on. |
| `OwnSoundness/Simd.lean` | SEM-11 adjacent-pair reduction at 2, 4 and 8 lanes, bounded shuffle indices, and the stage masks for square transpose. |
| `OwnSoundness/Model.lean` | Places, the tables, the analysis, the machine. |
| `OwnSoundness/Lemmas.lean`, `Abs.lean`, `Addr.lean` | The invariant `Abs` (an analysis state describes a store) and what an address denotes under it. |
| `OwnSoundness/Drop.lean`, `Write.lean`, `Acts.lean` | Each act keeps `Abs` and `Heap` (`act_sound`). |
| `OwnSoundness/Edge.lean` | Taking an edge keeps `Abs` (`enter_sound`, `refine_sound`). |
| `OwnSoundness/Sound.lean` | The owners an edge gives (`pass_sound`), the block invariant, `preservation`, `sound` and its corollaries. |
| `OwnSoundness/Exec.lean` | An executable run of the machine, proved to be one of its runs. |
| `OwnSoundness/Fixture.lean` | What a fixture verdict states; `rejected_of_faults`, which turns a run the search finds into `¬ Accepted`. |
| `OwnSoundness/ProgFixture.lean` | Frozen bodies read off the earlier analysis, with their verdicts. Nothing regenerates it. |
| `OwnSoundness/Correspondence.lean` | Source bodies over one resource, their `Prog`s, verdicts and source-rule refusals, and the table the shipping agreement law runs. |
| `OwnSoundness/FieldBorrow.lean` | Static record fields, permissions and result paths for a single receiver, and proofs for a loan followed by mutation and use. |
| `OwnSoundness/ParallelBorrow.lean` | Simultaneous disjoint field borrows, partitioned mutable splits, scope-pointer LIFO lifetime containment against `.staleBorrow`, and unbounded lexical `ScopeStack` safety. |
| `OwnSoundness/ShippingBinding.lean` | Pointer joins (`joins := [0]`), anchor rewrites and view holds (OWN-20, R3), field cases (`fieldAnchor`), failing-path finalization, and checked-body/revision evidence binding (`CheckedBinding`). |
| `OwnSoundness/ExplicitDrop.lean` | One slot under explicit drop and its source rule. |
| `OwnSoundness/Statements.lean` | The full statement of each theorem under "What is proved", proved by the theorem. |

## What is proved

A body is `Accepted` when its tables pass `Prog.wf` and some assignment of start states
to blocks is a fixed point of the analysis that passes every check. `validate` checks a
given assignment; no worklist is proved to find one. `Reachable P c` says the machine gets
from the entry of the body to the configuration `c`.

| Theorem | Statement |
|---|---|
| `sound` | An `Accepted` body reaches no fault. |
| `no_double_drop` | R1: no reachable `drop` is of a place with a dropped part. |
| `no_use_after_drop` | R2: no reachable use is of a place with a dropped part. |
| `no_view_drop` | R3: no reachable `drop` is of a `view` parameter's place. |
| `no_dangling_view` | OWN-20: no reachable use or drop is of a view whose anchor was dropped or rewritten. |
| `no_double_consume` | Consume: no reachable `free`, `release` or `own` argument gives up a block given up already. |
| `no_forged_owner` | Forge: no reachable consume is of a pointer that owns no block and is not null. |
| `no_stale_borrow` | Stale: no reachable walk of a `pointer` result comes after a consume of an owner of the block it points into, or a `dead` of the slot it points into. |
| `no_dead_element` | Ledger (§3.5): in the single-hole sequence ledger, no reachable read, walk, write beside, call, edge or length change sees an owning sequence's element while one is dead, and no length change runs without its proven precondition. |
| `preservation` | A step from a configuration the accepted start states describe (`Inv`) reaches one they describe; they describe no fault. |
| `act_sound` | One act: where `apply`'s checks pass on a state that describes the store and its owners, the act does not fault and `apply`'s state describes the store and owners it leaves. |
| `enter_sound` | One edge: `transfer`'s state describes the store after the edge binds its parameters. |
| `pass_sound` | One edge `check_edges` passes, over gives `wfGive` admits: the state after `transfer` describes the store and the owners after the edge gives its owning parameters their arguments. |
| `refine_sound` | A branch on a flag read that is not stale: the state kept for the edge taken describes the store. |
| `reach_of_exec` | A body that faults when `exec` runs it along a list of moves reaches that fault in the machine. |
| `ShippingBinding.join_accepted_sound`, `join_refused_faults` | All 80 `(BranchOp × BranchOp × AfterOp)` combinations of the 3-state `LIVE`/`MOVED`/`MAYBE` lattice: accepted cases lower to an `Accepted` 4-block CFG with exact-once finalization on both branches; refused cases reach `.useAfterDrop`/`.doubleDrop` and are `¬ Accepted`. |
| `ShippingBinding.ptr_join_accepted_sound`, `ptr_join_refused_faults` | Pointer-join CFG cases (`joins := [0]`) across two slots: accepted cases are `Accepted`; refused cases reach `.useAfterDrop`/`.doubleDrop` and are `¬ Accepted`. |
| `ShippingBinding.anchor_accepted_sound`, `anchor_refused_faults` | Anchor/view-hold cases (OWN-20, R3): accepted cases are `Accepted`; refused cases reach `.danglingView` or `.viewDrop` and are `¬ Accepted`. |
| `FieldBorrow.disjoint_write` | A write disjoint from the origin followed by use of the view is `Accepted` and reaches no fault. |
| `FieldBorrow.overlap_fault`, `ancestor_fault` | Writing or dropping an overlapping path, including any ancestor or the root, before use reaches `.danglingView` and rules out `Accepted`. |
| `FieldBorrow.forwarding_trans`, `parent_covers`, `whole_surface` | Permission containment composes. A parent covers any finite extension. Whole mutable access covers any summary, and whole shared access covers a summary with no writes. |
| `FieldBorrow.partial_not_whole` | A valid direct partial signature in this fragment has mode 1, loan 3 and source 0. No write permission covers the root. |
| `FieldBorrow.binding_valid_iff`, `binding_sound` | The boundary check succeeds exactly for valid bindings. Every valid binding gives an `Accepted` body with no reachable fault. |
| `FieldBorrow.freeze_change`, `private_regroup` | A change in the freeze decision implies a different concrete contract in either direction. A local field borrow can become unsafe despite unchanged public part names. |
| `ShippingBinding.field_cases_complete` | Every field case occurs in the list shared with the source laws. The kernel also checks that the list has no duplicates. |
| `ShippingBinding.field_rules`, `field_valid_iff` | The static rule for each field case agrees with the table. Absence of a static refusal is equivalent to validity of the supplied permissions. |
| `ShippingBinding.field_accepted_sound`, `field_refused_faults` | Each field program with no expected fault is `Accepted` and fault-free. Each expected fault is reachable and implies `¬ Accepted`. |
| `ShippingBinding.fail_path_accepted_sound`, `fail_path_refused_faults` | Failing-path cleanup CFG cases: accepted cases are `Accepted` and finalize exact-once on both normal and error paths; refused cases reach `.doubleDrop`/`.useAfterDrop` and are `¬ Accepted`. |
| `ShippingBinding.binding_matches_iff` | A well-formed `CheckedBinding` matches iff selector, `sourcesSha256`, `bodySha256`, `codeSha256`, `imageSha256`, `producerSha256`, and `memberRevision` all agree; unanchored or stale bindings are rejected. |
| `ParallelBorrow.parallel_disjoint_writes`, `parallel_overlap_fault`, `split_borrows_disjoint` | Two simultaneous disjoint field borrows admit independent writes without faulting (`Accepted`); any overlap between either borrow and either write reaches `.danglingView` and rules out `Accepted`; apart mutable partitions never alias and admit bidirectional disjoint writes. |
| `ParallelBorrow.scope_pointer_lifo_safe`, `scope_pointer_escape_fault`, `ScopeStack.run_preserves`, `ScopeStack.outer_drop_dangles` | Walking a slot-anchored pointer before `dead` is `Accepted` and fault-free while walking after `dead` reaches `.staleBorrow` (`¬ Accepted`); arbitrary nested LIFO `ScopeStack` operations preserve lifetime containment (`anchorDepth ≤ holderDepth < depth`), whereas dropping an outer slot out of order breaks `WellScoped`. |

All rest on `propext`, `Classical.choice` and `Quot.sound` at most.

## Shipping compiler and model

The move checker, the lowering and the model are linked by tests over a finite set of
bodies, not by a theorem. Evidence is bound to the revision it runs at: the law below runs
the `check_moves.hirsel` and lowering of the checkout under test, and the build of this
project fails if the law's table is not the one `Correspondence.lean` computes.

### Proved

* Everything under "What is proved", about the model.
* `Correspondence.holds_all`: for each of the 580 bodies of `Correspondence.cases`, the
  verdict `verdict` gives for its lowering `lower` is checked by the kernel: 329 are
  `Accepted` (`validate` passes on the solved start states) and 251 run in the machine
  to the named fault (142 use after drop, 85 double drop, 13 view drop, 11 dangling view),
  so are not `Accepted`. None is left open.
* `Correspondence.model_refusal_is_refused`: each of those bodies the model rejects, the
  source rules (`rules`) refuse.

Both are by kernel evaluation (`decide +kernel`) over the listed bodies. They are facts
about those bodies, not a correspondence theorem.

### Field correspondence

`FieldBorrow.program` maps each field index to a static `PStep` of the form
`(0, index, 0)`. Slot 0 holds the receiver, slot 1 is another possible owner, and
slot 2 holds the result. A `Borrow` records the actual origin. The program lends,
writes or drops, then uses the view. The proofs quantify over arbitrary finite
paths. The empty path is the whole receiver. A child write also invalidates a
view of its parent. A whole read with only a cursor write preserves a data view.

The contract fragment models one receiver after substitution and expansion of
named parts. For `mut r: Reader {data, mut cursor}` with `in r.data`, the shared
part expands to `input` and the writable part to `at`. The bound on a returned
place is checked independently of the next call's writes. A read may use a write
grant. Only writes conflict with live read-only results. The partial signature
predicate checks canonical paths and direct place anchors for this fragment of
CoreIR v22. It distinguishes whole reads with partial writes from whole exclusivity.
Indirect function values use the whole permission bound. At a loop back edge the
same captured receiver must have exactly the same access, even after narrowing.

`ShippingBinding.fieldAnchor` and `fieldVerdict` pair 36 cases with an expected
static rule and an independent machine outcome. For example, an alternate owner
violates the declared result even when a write to the original receiver is safe.
An effect-only row supplies no declaration to check. The table covers Reader,
Lru, nested and forwarded paths, writes restored before use, a failure edge,
and callback loops with a real back edge. Its checks include disjoint siblings
below nine inline fields. The table is separate from the 580-body shipping law.

For incremental checking, `private_regroup` exhibits a local caller borrowing
field 2 when `cursor` grows from `{at}` to `{at, stats}`. A write to `stats` now
faults on the later use. Callers that can name private fields need a dependency
on the concrete expansion, including for previously refused bodies. The example
uses equality of labels and paths and makes no claim about cache implementation.

### Tested

`shipping_field_cases` in
[`field_laws.hirsel`](../../compiler/hirsel-source-laws/field_laws.hirsel)
exercises 35 source programs and one wire case. The Lean build compares the
ordered case names and outcomes against `fieldVerdict`. A static refusal takes
precedence over a fault in the unchecked program. With no static refusal,
a reachable dangling view predicts a freeze error at source level. Seven
cases accept. The other 29 require a specific ownership rule (OWN-9, OWN-10,
OWN-17 or OWN-20) or rejection of unsorted paths by the partial-loan codec.
The source probes use replacement followed by disposal for field drops.
They compare fresh, session and checkpoint checks by borrow contracts on
success and by the complete first numbered finding on refusal.

`shipping_field_edits` runs the same three checks through
`differential.compare` and serializes and restores the checkpoint between
revisions. It changes origins, indexed projections, private part membership,
direct versus indirect calls and inferred writes with unchanged callers.
It checks that regrouping changes the verdict despite equal public function
facts. These are finite checks of the compiler built from the checkout.

`checker_and_lowering_agree_with_the_ownership_model`
(`compiler/hirsel-compiler/tests/ownership_model_laws.hirsel`) builds each body as a
Hirsel program over a `Note` resource, an owned local or a `view` parameter, with reads,
drops, moves, assignments, `if` joins, two-pass `while` loops, early `return`, `core.fail`
and scoped `view` anchors. For each:

* where `rules` refuses, the shipping checker must refuse with exactly that message (251
  model rejections and 4 bodies the model accepts but the rules refuse, below);
* otherwise the checker must accept, and the lowered bodies, run by the independent
  evaluator of `resource_native_laws.hirsel` (whose blocks are never reused, so a double
  drop or dangling read faults), must print what `output` derives from the source rules:
  each finalization, in order, on every path, including drop-flag-guarded finalization of
  an assignment over a maybe-moved value, finalization on early return and `core.fail`,
  and leak nothing (325 bodies, 49 of which end in a failure).

The expected values come from `rules` and `output` in Lean, which are written from the
source rules, not from the checker or the lowering.

In addition, `compiler/hirsel-compiler/tests/ownership_correspondence_laws.hirsel` exercises
accepted and refused joins/moves, anchor rewrites and view holds (`check_freeze.hirsel`),
failing-path `?`/`match` finalization (`lower_drop.hirsel`, `lower_resource.hirsel`), and
cryptographic checked-body/revision anchoring in `compiler/hirsel-compiler/evidence.hirsel`
(`hirsel.evidence.v2` refuses unanchored inputs, binds `sources_sha256`, `body_sha256`,
`code_sha256`, `image_sha256`, and `member.revision`, invalidates stale revisions on body
edits, and emits zero evidence on ownership refusal).

### Uncovered

* No theorem says `check_moves.hirsel` accepts only bodies whose lowering is `Accepted`,
  or that the shipping lowering of a body is the `Prog` `lower` gives. `lower` is the
  model's reading of a body; the evaluator run checks its outcome, not its shape.
* The field law checks source verdicts and the partial-loan codec. It does
  not compare lowered instructions or run the 36 model programs as native code.
  The model assumes resolved inline paths. It does not prove opacity or layout
  resolution, inference or SCC convergence, carried origins, the v22 codec or
  signature digest, pointer provenance, optimizer behavior, allocation or copy
  counts, API invalidation or warm-session parity.
* Other bodies outside the 580-body case grammar include more than one resource,
  pointer parameters and their joins, `match`, closures, calls that take a resource
  by `mut`, and loops that run other than twice.
* Drop flags: the lowering's flags are observed only through what is finalized; they are
  not related to the model's `cells`.
* consume, forge, stale and ledger: no shipping construct in the suite lowers to those
  acts. Their theorems are exercised only by `ProgFixture`.
* `ProgFixture` says nothing about the shipping compiler.

### Divergences

Four loop bodies are marked `strict`. A back edge must preserve the owner's entry
state even when the model finds no fault. An ordinary view blocks an overlapping
change only when the view can be observed afterwards. `demand_covers` proves that
backward propagation covers every finite path to an observation before the next
definition. `no_stale_use` gives the safety consequence for such a path. These
theorems assume the graph includes the execution edges and observations.

Among the 580 cases in the shipping law, no body the checker accepts is rejected by the model.

## Scope and idealizations

What the proof says is about the model. These are the places where the model says less
than a reader may expect.

**What the machine tracks.** For each place: live, dropped, or a dangling view. For each
flag slot its value, and for each flag read the value it saw. For each pointer parameter
the place it points at, or nothing. For each block of the heap whether it is allocated,
and for each value the block it owns, null, or nothing (`Store.heap`, `Store.val`).

- **Owners.** `consume v` frees the block `v` owns: it faults with
  `doubleConsume` if the block is free already and with `forgedOwner` if `v` owns
  nothing; giving up null does nothing. An owning `carrier P block v` install projects
  as `.consume v`, so double-consume and forged-owner on owning installs are proved.
  `define v`
  gives it a fresh block; a value of any other mode owns nothing from entry on. An edge gives each owning
  parameter its argument's value (`Store.give`). At entry each `Owned` value owns its own
  block and each `Null` value is null. The invariant `Heap` says an owner the analysis
  does not mark consumed holds null or an allocated block no other such owner holds.
- **Stale pointers**. A `pointer` result the lowering can follow is a
  pointer `r` of the model with `refs[r]`, the owners whose consume and the slots whose
  `dead` end it (`consumes`, `deads`), closed under the gives of edges. `point r t`
  (`Define` of the result) points it into the block owner `t` holds, or into slot `t`;
  `live r` (`Live`) faults with `staleBorrow` if a consume of an owner of that block, or
  that slot's `dead`, came since (`Store.ptr`). `Heap` says a pointer the analysis does
  not mark `gone` points into an allocated block, every owner of it the analysis does
  not mark consumed ends it, and a pointer into a slot is ended by its `dead`. A borrow
  whose stale bit an edge moves, a write covers (`full`, `deep`, `cased`) or an escape
  sets, a held borrow installed into a view or `Mut` carrier,
  a region-close hold, a borrow behind a box barrier invalidated by a `view` call
  (`Act::ViewCall`), and a `pointer` of an owner of no known block, are not lowered:
  the model does not have those rules.
- **The element ledger**. For owning `seq` carriers, an element is not
  a place of the lattice; the block's one open hole is `Store.hole`, and `AState.hole`
  tracks it. `hole p` (a drop, take or whole move out of element place `p`) faults with
  `deadElement` while a hole is open; `fill p` (a whole write) closes a hole at or under
  `p` and faults beside one; `reach p` (an address of `p`) faults through or beside one;
  `sealed` (a read or partial write of an element, any other drop, a call, a closed
  length instruction, a failure edge, a terminator) faults while one is open. Start
  states hold no hole, so none lives across an edge. `guard ok` is a length
  precondition: `facts` proves it (`ok`), or it is a raw store of an owning carrier's
  word or an unproven closed instruction, which faults (`LenWord` and `ElementHole` both
  run to `deadElement`). Facts are not modelled: a fixture states each guard. Map entry
  Live/Vacant tracking and owning `columns` per-row holes are not modelled.
- **What `Heap` leaves out.** A use of a consumed owner (`UseAfterConsume`), a join of
  two modes (`ModeJoin`), a leak, and the escape checks (`BorrowEscape`)
  are not faults of the machine. A failure edge that consumes a call's `own` arguments
  leaves them unconsumed in the model: the machine frees nothing on it, so
  `Heap` holds for the state before the call.

- **Places, not values.** A move leaves its source alone, so a use after a move is no
  fault. `Correspondence` lowers a source move of `x` as a drop of
  `x`, since the moved-to local is finalized in its place. A write to a place that is not live is no fault.
- **A use may always go through.** `ActStep.use_ok` has no condition; a use of a place
  with a dropped or dangling part may also fault. `sound` says the fault is not among
  the outcomes, which is the stronger claim.
- **Pointers from elsewhere name nothing.** A pointer from an `alloc`, a load or a
  call's result (`Src.none`) binds a parameter to no place. A drop or write through it
  is a step that changes nothing, and a use of it never faults. Its block is modelled
  only through the owner that holds it (`Store.val`).
- **Places under a run-time offset** (`cut`). A drop or write through one changes
  nothing in the machine. A use through one faults if any place under its static steps
  is dropped, A pointer to one binds a parameter to no place
  (`Src.eval`).
- **One join per address.** An address is based on at most one pointer parameter
  (`base`), so it reaches at most one join place. The `deref` read of an address
  is an address of its own, with its own `use`.
- **Join places are not places of the machine.** A join's root is the analysis's name
  for where its parameter points; only places below the join roots are dropped or left
  dangling (`Dangles`).
- **A finer join place takes the mark.** A drop marks the join places that may be the
  place dropped, except one with a finer marked place of its own join (`Prog.finer`)
  that lies whole over the dropped place from every place the join may point at where
  the coarser one reaches it. The coarser one is left undropped; any use or drop that
  reaches the dropped place through it overlaps the finer one.
- **Entry.** Nothing is dropped and no borrow is in force. A join's parameter points at
  nothing until an edge binds it. Any other parameter points only at a place it names,
  and one that names a single place points at it (`Initial`).
- **`dead`** drops the places inside the slot's tracked places, and `live` begins every
  place of the slot. Either leaves the views anchored on the slot dangling.
- **Borrows.** A borrow with one dest place ends when that place gets a new value
  (`end`), and `wf` asks that place to be below the join roots. A
  borrow with several dest places never ends, in the analysis or the machine.
- **Flag slots.** A flag changes by a `store` of it, or by a write through an address
  that names a place in its slot. The model has no write to a flag through a
  pointer that names nothing, so its `cells` must hold only guards of flag slots whose
  pointer does not escape.
- **Control.** A branch on a flag read goes by the value read. Any other terminator
  may take any of its edges, and an instruction with a failure edge may fail.
- **Failure edges.** An instruction that fails leaves the store as it was; a failing
  `drop` has done its acts.
- **View-derived places.** The analysis sets a bit on tracked whole destinations
  and their shadows when a copy reads a view or a view-derived place. Whole writes
  and slot lifetime changes clear the bit. An edge sets a join place's bit from the
  places it binds the join to (including a `pointer` remade from another join). The
  analysis refuses a drop whose address overlaps a place with the bit set (`hits`), and a
  copy reads the bit the same way: through a join, the join's own bit. The machine models
  the copy with `use` and `write` and has no fault for such a drop.
- **`sole` is given.** Whether a place is a single-field record that is no resource
  comes from the module's types; the model takes it as a table.

**Checks not modelled.** Call and row exclusivity of `mut` loans, writes through
shared and view carriers, region carriers, escape checks at `return`, use after consume,
mode joins, map entries, owning columns and bounds facts have no fault in the machine. The
theorems say nothing about them.

**Shape of the definitions.** The walk of `invalidate` carries fuel in Lean; `dfs_spec`
shows `tracked.length + 1` is never exhausted. `renew` sets all places of a write or a
`live` at once where a worklist would go place by place; the two agree because `begun` and `dropped` keep which halves of a state are present.
