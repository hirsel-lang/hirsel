import CheckedIR.TypedClaim

/- Exported together to test the admission harness on kernel-checked declarations.
   The reversed and self implications are valid theorems with the wrong goals. -/
namespace Preservation
open CheckedIR

def before := RequiredTyped
def stronger (b : EvidenceBundle) : Prop := RequiredTyped b ∧ b.format = "hirsel.evidence.v2"
def after := stronger
def weakened (_ : EvidenceBundle) : Prop :=
  ∀ (vb : ValidScalarBody) (args : List UInt64), evalValid vb args ≠ .outOfFuel

theorem preserves : ∀ b, after b → before b := fun _ h => h.left
-- This valid implication goes in the wrong direction for the weaker claim.
theorem reversed : ∀ b, before b → weakened b := fun _ h => h.left
theorem reflexive : ∀ b, after b → after b := fun _ h => h
theorem proofEdit : ∀ b, after b → before b := by
  intro b h
  exact And.left h

end Preservation
