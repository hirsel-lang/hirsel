import CheckedIR.PowerOfTwoContract
import HirselMachine.Contract

/-! The contract for one build. This module needs the build's evidence, which `hirsel verify`
exports, as `CheckedIR/EvidenceData.lean` and `CheckedIR/evidence.json`. -/

namespace HirselMachine
open CheckedIR

/-- The code that the build placed for this definition is not the replacement. -/
def Replaces (b : EvidenceBundle) : Prop :=
  ∃ ev, Decode.findDefinition b "member.is_power_of_two" = .ok ev ∧
    ev.member.codeSha256 ≠ Sha256.digest replacement.bytes

theorem buildContract :
    IsPowerOfTwoContract EvidenceData.bundle ∧ Replaces EvidenceData.bundle :=
  ⟨isPowerOfTwoContract powerOfTwoProof, _, rfl, code_digest ▸ by decide⟩

end HirselMachine

audit_axioms
