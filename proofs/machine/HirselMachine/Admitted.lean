import CheckedIR.PowerOfTwoContract
import HirselMachine.Admission
import HirselMachine.PowerOfTwo

/-! The proof that lets one build use the replacement. Like `Build`, it needs the build's
evidence. -/

namespace HirselMachine
open CheckedIR

theorem admitted : Admits EvidenceData.bundle "member.is_power_of_two" 1 "bool"
    [72, 141, 119, 255, 72, 49, 247, 49, 192, 49, 210, 72, 57, 254, 15, 146, 192, 195] :=
  ⟨by decide, _, _, replacement_refines powerOfTwoProof⟩

end HirselMachine

audit_axioms
