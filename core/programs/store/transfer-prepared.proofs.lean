import Hirsel.Statement

open Hirsel.Model Hirsel.Program

private theorem and_step (a b : Bool) :
    (if a then pure b else pure false : Prog Bool) = pure (a && b) := by
  cases a <;> rfl

private theorem given_step (a b : Bool) :
    Holds (do given a; pure b) ↔ (a = true → b = true) := by
  cases a
  · change True ↔ (false = true → b = true)
    simp
  · change b = true ↔ (true = true → b = true)
    simp

theorem Hirsel.Proof.store_1.transfer.an_accepted_rewrite_keeps_custody :
    Hirsel.Statement.store_1.transfer.an_accepted_rewrite_keeps_custody := by
  intro s o c t f r i one
  simp only [fn_store_1_transfer_an_accepted_rewrite_keeps_custody,
    fn_store_1_transfer_sequence_successor, and_step, pure_bind, Bool.false_and]
  apply (given_step _ _).mpr
  simp only [Bool.and_eq_true, beq_iff_eq, bne_iff_ne, gt_iff, lt_iff, ge_iff, le_iff, toInt_u32,
    ne_eq, ← UInt32.toNat_inj]
  omega
