import CheckedIR.AxiomAudit
import HirselMachine.Refusals

/-! The statement to recheck, for any build's evidence. A consumer reads this file and
`HirselMachine/Refinement.lean`. The proofs need no reading. -/

namespace HirselMachine
open CheckedIR

/-- The code with this digest refines the checked `member.is_power_of_two`, and the three near
copies do not. -/
def IsPowerOfTwoContract (b : EvidenceBundle) : Prop :=
  Sha256.digest replacement.bytes =
      "cf12988ed6daa6c167df65f51f6869894daa1ca3d481b17780167995483608a6" ∧
    replacement.Refines b "member.is_power_of_two" 1 "bool" ∧
    ∀ wrong ∈ [zeroIsPower, noStatus, losesRbx],
      ¬ { replacement with bytes := wrong }.Refines b "member.is_power_of_two" 1 "bool"

theorem isPowerOfTwoContract {b : EvidenceBundle} (claim : PowerOfTwoTyped b) :
    IsPowerOfTwoContract b := by
  refine ⟨code_digest, replacement_refines claim, ?_⟩
  simp only [List.forall_mem_cons, List.not_mem_nil, false_implies, implies_true, and_true]
  exact ⟨zeroIsPower_refused claim, noStatus_refused b _, losesRbx_refused b _⟩

end HirselMachine
