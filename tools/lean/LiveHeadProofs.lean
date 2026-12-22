/-
  Proofs about the generated store.maintenance (Generated/LiveHead.lean). Hand-written.
-/
import Generated.LiveHead

namespace LiveHeadProofs
open store.maintenance

/-- The live head is selected exactly when the capture and the head agree on all 16 fields and
    the head's keyed roots fit the record. -/
theorem selected_iff (capture head : ForkScope) (captured held : RootStamps) :
    live_head_selected capture captured head held = true ↔
      capture = head ∧ captured = held ∧ held.keyed_count ≤ 7 := by
  cases capture; cases head; cases captured; cases held
  simp only [live_head_selected, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq,
    ForkScope.mk.injEq, RootStamps.mk.injEq]
  constructor <;> intro h <;> simp_all

end LiveHeadProofs
