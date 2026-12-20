import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval
import CheckedIR.Spec
import CheckedIR.EvidenceData

namespace CheckedIR
namespace PowerOfTwo

open Spec

def decoded : Except String ValidScalarBody :=
  match Decode.findDefinition EvidenceData.bundle "member.is_power_of_two" with
  | .ok ev => validateDefinition ev "member.is_power_of_two" ["u64"] "bool"
  | .error e => .error e

private def emptyBody : Body :=
  { taskBase := 0, values := 0, sites := [], origins := [], raises := [],
    addresses := [], steps := [], blocks := [], insts := [], calls := [],
    edges := [], arms := [], pool := [], args := [], spelling := "" }

private def body : Body :=
  match EvidenceData.bundle.definitions.find? (fun d => d.selector == "member.is_power_of_two") with
  | some d => d.body
  | none => emptyBody

theorem valid : ∃ vb, decoded = .ok vb := by
  have hf : decoded.isOk = true := by decide +kernel
  cases h : decoded with
  | ok vb => exact ⟨vb, rfl⟩
  | error e => rw [h] at hf; cases hf

private theorem decided : decidedShape body 64 decoded = true := by
  decide +kernel

/-- The reference the compiled body must match, stated on naturals. -/
private def reference (x : Nat) : UInt64 :=
  if x = 0 then 0 else if x &&& (x - 1) = 0 then 1 else 0

private theorem eval (x : UInt64) : evalBody body 64 [x] = .returned [reference x.toNat] := by
  have hx := x.toNat_lt
  change x.toNat < 2 ^ 64 at hx
  by_cases h0 : x.toNat = 0
  · have hz : x = 0 := UInt64.toNat_inj.mp (by simpa using h0)
    subst hz
    simp [body, EvidenceData.bundle, evalBody, evalBlock, stepInsts, stepInst,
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
    simp [body, EvidenceData.bundle, evalBody, evalBlock, stepInsts, stepInst,
      evalUnsignedBinary, evalUnsignedCompare, takeEdge, evalList, Env.bindMany, Env.set,
      sliceList, IntTy.isSigned, reference, hne, h0, h1, hand]

private theorem reference_bool (x : Nat) (hx : x < 2 ^ 64) :
    boolFor (powerOfTwo64 x) (reference x) := by
  unfold reference boolFor powerOfTwo64
  by_cases h0 : x = 0
  · right
    refine ⟨?_, by simp [h0]⟩
    rintro ⟨k, _, hk⟩
    have : 0 < 2 ^ k := Nat.pow_pos (by omega)
    omega
  · have hiff := Nat.and_sub_one_eq_zero_iff_isPowerOfTwo h0
    have hpow : (∃ k, k < 64 ∧ x = 2 ^ k) ↔ x.isPowerOfTwo := by
      constructor
      · rintro ⟨k, _, hk⟩; exact ⟨k, hk⟩
      · rintro ⟨k, hk⟩
        refine ⟨k, Nat.lt_of_not_le fun hge => ?_, hk⟩
        have : 2 ^ 64 ≤ 2 ^ k := Nat.pow_le_pow_right (by omega) hge
        omega
    by_cases ha : x &&& (x - 1) = 0
    · left
      exact ⟨hpow.mpr (hiff.mp ha), by simp [h0, ha]⟩
    · right
      exact ⟨fun hp => ha (hiff.mpr (hpow.mp hp)), by simp [h0, ha]⟩

theorem spec (x : UInt64) :
    ∃ vb r, decoded = .ok vb ∧ evalValid vb [x] = .returned [r] ∧
      boolFor (powerOfTwo64 x.toNat) r := by
  obtain ⟨vb, hvb⟩ := valid
  refine ⟨vb, reference x.toNat, hvb, ?_, reference_bool x.toNat x.toNat_lt⟩
  rw [evalValid_of_decided body 64 decided hvb, eval]

end PowerOfTwo
end CheckedIR
