import CheckedIR.EvidenceData
import HirselMachine.Contract

/-! The contract for one build. This module needs the build's evidence as
`CheckedIR/EvidenceData.lean` and `CheckedIR/evidence.json`. -/

namespace HirselMachine
open CheckedIR CheckedIR.Spec HirselMachine.PowerOfTwo

private def decodedPowerOfTwo : Except String ValidScalarBody :=
  match Decode.findDefinition EvidenceData.bundle "member.is_power_of_two" with
  | .ok ev => validateDefinition ev "member.is_power_of_two" ["u64"] "bool"
  | .error e => .error e

private def emptyBody : Body :=
  { taskBase := 0, values := 0, sites := [], origins := [], raises := [],
    addresses := [], steps := [], blocks := [], insts := [], calls := [],
    edges := [], arms := [], pool := [], args := [], spelling := "" }

private def powerOfTwoBody : Body :=
  match EvidenceData.bundle.definitions.find? (fun d => d.selector == "member.is_power_of_two") with
  | some d => d.body
  | none => emptyBody

private theorem powerOfTwoValid : ∃ vb, decodedPowerOfTwo = .ok vb := by
  have hf : decodedPowerOfTwo.isOk = true := by decide +kernel
  cases h : decodedPowerOfTwo with
  | ok vb => exact ⟨vb, rfl⟩
  | error e => rw [h] at hf; cases hf

private theorem powerOfTwoDecided : decidedShape powerOfTwoBody 64 decodedPowerOfTwo = true := by
  decide +kernel

private theorem powerOfTwoEval (x : UInt64) :
    evalBody powerOfTwoBody 64 [x] = .returned [reference x.toNat] := by
  have hx := x.toNat_lt
  change x.toNat < 2 ^ 64 at hx
  by_cases h0 : x.toNat = 0
  · have hz : x = 0 := UInt64.toNat_inj.mp (by simpa using h0)
    subst hz
    simp [powerOfTwoBody, EvidenceData.bundle, evalBody, evalBlock, stepInsts, stepInst,
      evalUnsignedCompare, takeEdge, evalList, Env.bindMany, Env.set,
      sliceList, IntTy.isSigned, reference]
  · have hne : x ≠ 0 := fun h => h0 (by simp [h])
    have h1 : 1 ≤ x.toNat := by omega
    have hlt : x.toNat - 1 < 2 ^ 64 := by omega
    have hsub : (UInt64.ofNat (x.toNat - 1)).toNat = x.toNat - 1 :=
      UInt64.toNat_ofNat_of_lt' hlt
    have hand : (x &&& UInt64.ofNat (x.toNat - 1) == 0) =
        decide (x.toNat &&& (x.toNat - 1) = 0) := by
      rw [Bool.eq_iff_iff, beq_iff_eq, decide_eq_true_iff, ← UInt64.toNat_inj,
        UInt64.toNat_and, hsub]
      rfl
    simp [powerOfTwoBody, EvidenceData.bundle, evalBody, evalBlock, stepInsts, stepInst,
      evalUnsignedBinary, evalUnsignedCompare, takeEdge, evalList, Env.bindMany, Env.set,
      sliceList, IntTy.isSigned, reference, hne, h0, h1, hand]

private theorem powerOfTwoProof : PowerOfTwoTyped EvidenceData.bundle := by
  intro x
  obtain ⟨vb, hvb⟩ := powerOfTwoValid
  have heval : evalValid vb [x] = .returned [reference x.toNat] := by
    rw [evalValid_of_decided powerOfTwoBody 64 powerOfTwoDecided hvb, powerOfTwoEval]
  unfold decodedPowerOfTwo at hvb
  cases hf : Decode.findDefinition EvidenceData.bundle "member.is_power_of_two" with
  | error e => rw [hf] at hvb; cases hvb
  | ok ev =>
    rw [hf] at hvb
    exact ⟨ev, vb, reference x.toNat, rfl, hvb, heval, reference_bool x.toNat x.toNat_lt⟩

/-- The code that the build placed for this definition is not the replacement. -/
def Replaces (b : EvidenceBundle) : Prop :=
  ∃ ev, Decode.findDefinition b "member.is_power_of_two" = .ok ev ∧
    ev.member.codeSha256 ≠ Sha256.digest replacement.bytes

theorem buildContract :
    IsPowerOfTwoContract EvidenceData.bundle ∧ Replaces EvidenceData.bundle :=
  ⟨isPowerOfTwoContract powerOfTwoProof, _, rfl, code_digest ▸ by decide⟩

end HirselMachine

audit_axioms
