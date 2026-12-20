import CheckedIR.PowerOfTwo
import CheckedIR.TypedClaim

/- Export this test module on its own with the same generated EvidenceData
   as PowerOfTwoContract. It gives the offline checker a different proof
   of exactly the registered goal, without editing the contract. -/
namespace CheckedIR

private theorem fromValidated (x : UInt64) :
    ∃ ev vb r,
      Decode.findDefinition EvidenceData.bundle "member.is_power_of_two" = .ok ev ∧
      validateDefinition ev "member.is_power_of_two" ["u64"] "bool" = .ok vb ∧
      evalValid vb [x] = .returned [r] ∧ Spec.boolFor (Spec.powerOfTwo64 x.toNat) r := by
  obtain ⟨vb, r, valid, ran, result⟩ := PowerOfTwo.spec x
  unfold PowerOfTwo.decoded at valid
  cases found : Decode.findDefinition EvidenceData.bundle "member.is_power_of_two" with
  | error e => simp [found] at valid
  | ok ev =>
    rw [found] at valid
    exact ⟨ev, vb, r, rfl, valid, ran, result⟩

theorem powerOfTwoProof : PowerOfTwoTyped EvidenceData.bundle := fromValidated

end CheckedIR
