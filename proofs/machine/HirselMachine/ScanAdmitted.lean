import CheckedIR.AxiomAudit
import HirselMachine.ScanIR
import HirselMachine.ScanWitness

namespace HirselMachine
open CheckedIR X86

private theorem restore {b : Body} {xs : List Byte} {n pc s}
    (h : Borrow.Returns (placeless b) xs n pc s) : Borrow.Returns b xs n pc s := by
  have same : Borrow.step (placeless b) xs = Borrow.step b xs := by
    funext state inst
    cases inst <;> rfl
  have block (p st) : Borrow.block (placeless b) xs p st = Borrow.block b xs p st := by
    unfold Borrow.block
    rw [same]
    rfl
  induction h with
  | ret h => exact .ret (by rwa [← block])
  | next h _ ih => exact .next (by rwa [← block]) ih

theorem scanAdmitted : Implements scanSubject "scan.first" .bytes "u64"
    [72, 139, 79, 8, 72, 139, 63, 49, 192, 72, 57, 200, 116, 12, 64, 56, 52, 7,
      116, 6, 72, 141, 64, 1, 117, 239, 49, 210, 195] := by
  intro b holds
  unfold fits at holds
  obtain ⟨machine, holds⟩ := Bool.and_eq_true_iff.1 holds
  split at holds
  · cases holds
  rename_i ev found
  dsimp only at holds
  obtain ⟨valid, equal⟩ := Bool.and_eq_true_iff.1 holds
  refine ⟨eq_of_beq machine, by decide, rfl, ev, found, valid, fun xs byte small => ?_⟩
  refine ⟨restore ?_, scanSteps byte xs + 3, fun _ _ _ _ _ _ _ _ e borrow => scan_runs e borrow small⟩
  rw [of_decide_eq_true equal]
  exact scanIR xs byte small

end HirselMachine

audit_axioms
