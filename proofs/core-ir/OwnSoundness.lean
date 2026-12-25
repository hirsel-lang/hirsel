import OwnSoundness.Simd
import OwnSoundness.ProgFixture
import OwnSoundness.Statements
import OwnSoundness.Correspondence
import OwnSoundness.ShippingBinding
import OwnSoundness.ParallelBorrow

/-!
# Soundness of an ownership analysis over CoreIR-shaped bodies, joins included

A Lean 4 model of a place-based ownership analysis and a proof that a body it accepts drops
no place twice (R1), uses no place after its drop (R2), drops no `view` parameter's place
(R3), neither uses nor drops a view after its anchor is dropped or rewritten (OWN-20),
gives up no block twice (consume), gives up no block through a pointer that owns none
(forge), walks no pointer into a block given up or a slot whose storage ended (stale), and
sees no element of an owning carrier while it holds no value (ledger), on any path. The
bodies may have joins: pointer block parameters that stand for a different place on each
incoming edge, as a `match` lowers to.

The theorems are about the model. The shipping compiler has no pass that computes the
model's tables or start states; how its move checker and lowering relate to the model is
tested, not proved (`Correspondence`, and `README.md`).

## The statement

`Accepted P` says some assignment of start states to blocks is a fixed point of the
analysis that passes every check, over tables that pass the checks of `Prog.wf`.
`Reachable P c` says the machine of `Model.lean` gets from the entry of the body to `c`.

* `sound : Accepted P → ¬ Reachable P (.fault k)`
* `no_double_drop`, `no_use_after_drop`, `no_view_drop`, `no_dangling_view`,
  `no_double_consume`, `no_forged_owner`, `no_stale_borrow`, `no_dead_element`: `sound`
  for each of the eight faults.
* `preservation`: a step from a configuration the accepted start states describe reaches
  one they describe, and they describe no fault.

`sound` has no hypothesis besides `Accepted`.

## Modules

* `Model`: places, the tables, the analysis, the machine.
* `Lemmas`, `Abs`, `Addr`: the invariant `Abs` (an analysis state describes a store) and
  what an address denotes under it. `Heap` (`Model`): the owners describe the heap.
* `Drop`, `Write`, `Acts`: each act keeps `Abs` and `Heap` (`act_sound`).
* `Edge`: taking an edge keeps `Abs` (`enter_sound`, `refine_sound`).
* `Sound`: the owners an edge gives (`pass_sound`), the block invariant, `preservation`,
  `sound` and its corollaries.
* `Exec`: an executable run of the machine (`exec_steps`, `reach_of_exec`).
* `Fixture`: what a fixture verdict states, and `rejected_of_faults`, which checks a run
  the search finds to a fault.
* `ProgFixture`: frozen bodies with their verdicts. They were read off an earlier
  analysis that no longer ships and are no longer regenerated; they exercise the model,
  not the shipping compiler.
* `Correspondence`: source bodies over one resource, lowered to `Prog`s, with the model's
  verdict and the source rules' refusal kernel-checked for each, and the table the
  shipping agreement law runs.
* `ShippingBinding`: pointer joins (`joins := [0]`), anchor rewrites and view holds
  (OWN-20, R3), failing-path finalization, and checked-body/revision evidence binding
  corresponding to `check_moves.hirsel`, `check_freeze.hirsel`, `lower_drop.hirsel`,
  `lower_resource.hirsel`, and `evidence.hirsel`.
* `ExplicitDrop`: one slot under explicit drop and its source rule.
* `FieldBorrow`: field paths, named parts, permission containment, and live
  view preservation and invalidation. `ShippingBinding.fieldAnchor` enumerates
  the cases checked against the compiler by `shipping_field_cases`.
* `ParallelBorrow`: simultaneous field borrows and partitioned mutable splits,
  pointer-lifetime containment against `.staleBorrow`, and an unbounded lexical
  scope stack (`ScopeStack.run_preserves`, `ScopeStack.outer_drop_dangles`).

## Axioms

Each theorem rests on Lean's three standard axioms at most. `lake build` fails if one of
these messages changes.
-/

namespace Hirsel.CoreIR.Own

/--
info: 'Hirsel.CoreIR.Own.act_sound' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms act_sound

/--
info: 'Hirsel.CoreIR.Own.enter_sound' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms enter_sound

/--
info: 'Hirsel.CoreIR.Own.pass_sound' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms pass_sound

/--
info: 'Hirsel.CoreIR.Own.refine_sound' depends on axioms: [propext, Quot.sound]
-/
#guard_msgs in
#print axioms refine_sound

/--
info: 'Hirsel.CoreIR.Own.preservation' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms preservation

/--
info: 'Hirsel.CoreIR.Own.sound' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms sound

/--
info: 'Hirsel.CoreIR.Own.no_double_drop' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms no_double_drop

/--
info: 'Hirsel.CoreIR.Own.no_use_after_drop' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms no_use_after_drop

/--
info: 'Hirsel.CoreIR.Own.no_view_drop' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms no_view_drop

/--
info: 'Hirsel.CoreIR.Own.no_dangling_view' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms no_dangling_view

/--
info: 'Hirsel.CoreIR.Own.no_double_consume' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms no_double_consume

/--
info: 'Hirsel.CoreIR.Own.no_forged_owner' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms no_forged_owner

/--
info: 'Hirsel.CoreIR.Own.no_stale_borrow' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms no_stale_borrow

/--
info: 'Hirsel.CoreIR.Own.no_dead_element' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms no_dead_element

/--
info: 'Hirsel.CoreIR.Own.exec_steps' depends on axioms: [propext, Quot.sound]
-/
#guard_msgs in
#print axioms exec_steps

/--
info: 'Hirsel.CoreIR.Own.reach_of_exec' depends on axioms: [propext, Quot.sound]
-/
#guard_msgs in
#print axioms reach_of_exec

/--
info: 'Hirsel.CoreIR.Own.rejected' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms rejected

/--
info: 'Hirsel.CoreIR.Own.rejected_of_faults' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms rejected_of_faults

/--
info: 'Hirsel.CoreIR.Own.Fixture.verdicts' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms Fixture.verdicts

/--
info: 'Hirsel.CoreIR.Own.Correspondence.holds_all' depends on axioms: [propext]
-/
#guard_msgs in
#print axioms Correspondence.holds_all

/--
info: 'Hirsel.CoreIR.Own.Correspondence.model_refusal_is_refused' depends on axioms: [propext]
-/
#guard_msgs in
#print axioms Correspondence.model_refusal_is_refused

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.join_accepted_sound' depends on axioms: [propext]
-/
#guard_msgs in
#print axioms ShippingBinding.join_accepted_sound

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.join_refused_faults' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ShippingBinding.join_refused_faults

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.ptr_join_accepted_sound' depends on axioms: [propext]
-/
#guard_msgs in
#print axioms ShippingBinding.ptr_join_accepted_sound

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.ptr_join_refused_faults' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ShippingBinding.ptr_join_refused_faults

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.anchor_accepted_sound' depends on axioms: [propext]
-/
#guard_msgs in
#print axioms ShippingBinding.anchor_accepted_sound

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.anchor_refused_faults' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ShippingBinding.anchor_refused_faults

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.fail_path_accepted_sound' depends on axioms: [propext]
-/
#guard_msgs in
#print axioms ShippingBinding.fail_path_accepted_sound

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.fail_path_refused_faults' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ShippingBinding.fail_path_refused_faults

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.binding_matches_iff' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ShippingBinding.binding_matches_iff

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.disjoint_write' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms FieldBorrow.disjoint_write

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.overlap_fault' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms FieldBorrow.overlap_fault

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.ancestor_fault' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms FieldBorrow.ancestor_fault

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.forwarding_trans' depends on axioms: [propext, Quot.sound]
-/
#guard_msgs in
#print axioms FieldBorrow.forwarding_trans

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.parent_covers' depends on axioms: [propext, Quot.sound]
-/
#guard_msgs in
#print axioms FieldBorrow.parent_covers

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.whole_surface' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms FieldBorrow.whole_surface

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.partial_not_whole' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms FieldBorrow.partial_not_whole

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.binding_valid_iff' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms FieldBorrow.binding_valid_iff

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.binding_sound' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms FieldBorrow.binding_sound

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.freeze_change' does not depend on any axioms
-/
#guard_msgs in
#print axioms FieldBorrow.freeze_change

/--
info: 'Hirsel.CoreIR.Own.FieldBorrow.private_regroup' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms FieldBorrow.private_regroup

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.field_cases_complete' depends on axioms: [propext]
-/
#guard_msgs in
#print axioms ShippingBinding.field_cases_complete

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.field_rules' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ShippingBinding.field_rules

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.field_valid_iff' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ShippingBinding.field_valid_iff

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.field_accepted_sound' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ShippingBinding.field_accepted_sound

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.field_refused_faults' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ShippingBinding.field_refused_faults

/--
info: 'Hirsel.CoreIR.Own.ParallelBorrow.parallel_disjoint_writes' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ParallelBorrow.parallel_disjoint_writes

/--
info: 'Hirsel.CoreIR.Own.ParallelBorrow.parallel_overlap_fault' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ParallelBorrow.parallel_overlap_fault

/--
info: 'Hirsel.CoreIR.Own.ParallelBorrow.split_borrows_disjoint' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ParallelBorrow.split_borrows_disjoint

/--
info: 'Hirsel.CoreIR.Own.ParallelBorrow.scope_pointer_lifo_safe' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ParallelBorrow.scope_pointer_lifo_safe

/--
info: 'Hirsel.CoreIR.Own.ParallelBorrow.scope_pointer_escape_fault' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms ParallelBorrow.scope_pointer_escape_fault

/--
info: 'Hirsel.CoreIR.Own.ParallelBorrow.ScopeStack.run_preserves' depends on axioms: [propext, Quot.sound]
-/
#guard_msgs in
#print axioms ParallelBorrow.ScopeStack.run_preserves

/--
info: 'Hirsel.CoreIR.Own.ParallelBorrow.ScopeStack.outer_drop_dangles' depends on axioms: [propext, Quot.sound]
-/
#guard_msgs in
#print axioms ParallelBorrow.ScopeStack.outer_drop_dangles

end Hirsel.CoreIR.Own
