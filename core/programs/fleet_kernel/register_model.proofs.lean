import Hirsel.Statement

open Hirsel.Model Hirsel.Program

/-- The search for the winning permit always ends with an answer. -/
theorem settle_winner_ends (s) :
    ∃ winner, fn_fleet_kernel_1_register_model_settle_winner s = pure winner := by
  unfold fn_fleet_kernel_1_register_model_settle_winner
  generalize s.open_permits = permits
  induction permits with
  | nil => exact ⟨none, by simp⟩
  | cons p rest ih =>
    by_cases a : p.expect_epoch.toNat < s.head.epoch.toNat <;>
      by_cases b : s.head.permit_attempt = p.attempt <;>
      by_cases c : p.expect_epoch.toNat < s.head.permit_epoch.toNat <;>
      first
      | (refine ⟨some p.target_node, ?_⟩; simp [a, b, c]; done)
      | simpa [a, b, c] using ih

theorem settle_winner_empty (s : Rec_fleet_kernel_1_register_model_RegState)
    (empty : s.open_permits = []) :
    fn_fleet_kernel_1_register_model_settle_winner s = pure none := by
  simp [fn_fleet_kernel_1_register_model_settle_winner, empty]

theorem Hirsel.Proof.fleet_kernel_1.register_model.settling_keeps_the_writer :
    Hirsel.Statement.fleet_kernel_1.register_model.settling_keeps_the_writer := by
  intro s won _
  obtain ⟨winner, found⟩ := settle_winner_ends s
  cases winner <;>
    simp [fn_fleet_kernel_1_register_model_settling_keeps_the_writer,
      fn_fleet_kernel_1_register_model_reg_step, fn_fleet_kernel_1_register_model_writer_node,
      found, settle_winner_empty, listClear, listIsEmpty] <;> rfl

theorem Hirsel.Proof.fleet_kernel_1.register_model.the_first_writer_is_node_one :
    Hirsel.Statement.fleet_kernel_1.register_model.the_first_writer_is_node_one :=
  fun _ _ => rfl
