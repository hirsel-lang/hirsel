import HirselMachine.Refinement

/-! The one statement that lets a build use code because of a theorem. Hirsel pins this
module's export, and reads the arguments of `Admits` back out of a proof. -/

namespace HirselMachine
open CheckedIR

/-- The bytes `code` may stand in for the definition that `b` holds for `selector`. -/
def Admits (b : EvidenceBundle) (selector : String) (arity : Nat) (result : String)
    (code : List Nat) : Prop :=
  (∀ n ∈ code, n < 256) ∧
    ∃ clobbers steps,
      Candidate.Refines ⟨code.map (BitVec.ofNat 8), clobbers, steps⟩ b selector arity result

end HirselMachine
