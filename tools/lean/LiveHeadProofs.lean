import Lean.Elab.Command
import Generated.LiveHead

/-!
The live-head test of a Store capture, over the definition `hirsel lean extract` writes from
`core/programs/store/maintenance-live-head.hirsel`. Equality of the two records covers each of
their fields, so a field the test does not compare fails the proof.
-/
namespace store.maintenance

theorem live_head_selected_iff (capture : ForkScope) (captured : RootStamps)
    (head : ForkScope) (held : RootStamps) :
    live_head_selected capture captured head held = true ↔
      capture = head ∧ captured = held ∧ held.keyed_count ≤ 7 := by
  cases capture; cases captured; cases head; cases held
  simp only [live_head_selected, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq,
    ForkScope.mk.injEq, RootStamps.mk.injEq]
  constructor <;> intro h <;> simp_all

end store.maintenance

open Lean in
run_cmd do
  for axiomName in ← collectAxioms ``store.maintenance.live_head_selected_iff do
    unless [``propext, ``Classical.choice, ``Quot.sound].contains axiomName do
      throwError "live_head_selected_iff depends on unexpected axiom {axiomName}"
