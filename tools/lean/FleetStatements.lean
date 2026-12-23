import FleetRefinement

set_option warningAsError true

open Veil FleetMoveVeil FleetRegister fleet_kernel.register_model

private noncomputable abbrev model := FleetMoveVeil.relationalTransitionSystem UInt64 Nat UInt64 A C

example (e n : UInt64) : model.init th genesis ∧ Project (initial_state e n) genesis :=
  ⟨FleetRegister.init, initial e n⟩

example {s a t} (r : Reach s) (enabled : Enabled s a) (ok : reg_step s a = .ok t)
    {v : V} (rv : model.reachable th v) (p : Project s v) :
    v.writer = writer_node s ∧ ∃ w, model.next th v w ∧ Project t w ∧ w.writer = writer_node t :=
  reg_step_refines r enabled ok rv p

example {s} (r : Reach s) :
    (∃ v, model.reachable th v ∧ Project s v ∧ v.writer = writer_node s ∧
      FleetMoveVeil.Safeties T V UInt64 Nat UInt64 A C F th v) ∧
    ∀ x ∈ s.epoch_winners, ∀ y ∈ s.epoch_winners, x.epoch = y.epoch → x.holder = y.holder :=
  register_fenced r

#print axioms FleetRegister.reg_step_refines
#print axioms FleetRegister.register_fenced

open Lean in
run_cmd do
  let allowed := #[`propext, `Classical.choice, `Quot.sound]
  for name in #[``FleetRegister.init, ``initial, ``reg_step_refines, ``register_fenced] do
    let some (.thmInfo _) := (← getEnv).find? name | throwError "missing theorem {name}"
    for axiomName in ← collectAxioms name do
      unless allowed.contains axiomName do
        throwError "{name} depends on unexpected axiom {axiomName}"
  logInfo "Fleet register statements and axioms checked"
