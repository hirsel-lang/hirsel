import CheckedIR.AxiomAudit
import CheckedIR.PowerOfTwo
import CheckedIR.TypedClaim

/-!
The build's root theorem of `hirsel.claim.member.power_of_two.v1`,
`CheckedIR.powerOfTwoProof : PowerOfTwoTyped EvidenceData.bundle`, restated through
`Decode.findDefinition`, `validateDefinition` and `evalValid` so weakening it fails the build.
-/

namespace CheckedIR

open Spec in
theorem powerOfTwoProof : PowerOfTwoTyped EvidenceData.bundle := by
  intro x
  obtain ⟨vb, r, hvb, heval, hbool⟩ := PowerOfTwo.spec x
  unfold PowerOfTwo.decoded at hvb
  cases hf : Decode.findDefinition EvidenceData.bundle "member.is_power_of_two" with
  | error e => rw [hf] at hvb; cases hvb
  | ok ev => rw [hf] at hvb; exact ⟨ev, vb, r, rfl, hvb, heval, hbool⟩

audit_axioms

end CheckedIR
