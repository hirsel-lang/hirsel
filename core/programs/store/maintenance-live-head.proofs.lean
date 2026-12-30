import Hirsel.Statement

open Hirsel.Model Hirsel.Program

theorem beq_decide (a b : UInt64) : (a == b) = decide (a = b) := by
  rw [Bool.eq_iff_iff]; simp

theorem and_step (p q : Prop) [Decidable p] [Decidable q] :
    (if p then pure (decide q) else pure false : Prog Bool) = pure (decide (p ∧ q)) := by
  by_cases h : p <;> simp [h]

/-- Equality of two records covers each of their fields, so a field `live_head_selected` does not
compare leaves this unprovable. -/
theorem live_head_selected_eq (capture : Rec_store_1_maintenance_ForkScope)
    (captured : Rec_store_1_maintenance_RootStamps) (head : Rec_store_1_maintenance_ForkScope)
    (held : Rec_store_1_maintenance_RootStamps) :
    fn_store_1_maintenance_live_head_selected capture captured head held =
      pure (decide (capture = head ∧ captured = held ∧ le held.keyed_count 7 = true)) := by
  cases capture; cases captured; cases head; cases held
  simp only [fn_store_1_maintenance_live_head_selected, pure_bind, Bool.false_eq_true,
    beq_iff_eq, Rec_store_1_maintenance_ForkScope.mk.injEq,
    Rec_store_1_maintenance_RootStamps.mk.injEq, beq_decide, decide_eq_true_eq, false_and,
    decide_false, and_step]
  exact congrArg pure (decide_eq_decide.mpr
    ⟨fun h => by simp only [h, and_self], fun h => by simp only [h, and_self]⟩)

theorem Hirsel.Proof.store_1.maintenance.live_head_is_an_exact_match :
    Hirsel.Statement.store_1.maintenance.live_head_is_an_exact_match := by
  intro capture captured head held
  rw [fn_store_1_maintenance_live_head_is_an_exact_match, live_head_selected_eq]
  by_cases a : capture = head <;> by_cases b : captured = held <;>
    cases c : le held.keyed_count 7 <;> simp only [a, b, c, beq_self_eq_true] <;> simp [a, b] <;> rfl
