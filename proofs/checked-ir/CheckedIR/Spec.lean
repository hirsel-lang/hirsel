import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval

namespace CheckedIR
namespace Spec

/-- The least positive number of 64-bit words sufficient for `n` names. -/
def minimumWords (n w : Nat) : Prop :=
  0 < w ∧ w < 2 ^ 64 ∧ n ≤ 64 * w ∧ ∀ k : Nat, 0 < k → n ≤ 64 * k → w ≤ k

/-- Bit `i` of `mask` is set iff name `64 * (w - 1) + i` lies below `n`, for all `0 ≤ i < 64`. -/
def exactTailMask (n w : Nat) (mask : UInt64) : Prop :=
  ∀ i : Nat, i < 64 → ((mask.toNat >>> i) &&& 1 = 1 ↔ 64 * (w - 1) + i < n)

def checkMinimumWords (n w : Nat) : Bool :=
  let expected := if n == 0 then 1 else (n + 63) / 64
  decide (w = expected ∧ w < 2 ^ 64)

def checkExactTailMask (n w : Nat) (mask : UInt64) : Bool :=
  (List.range 64).all fun i =>
    decide (((mask.toNat >>> i) &&& 1 = 1) ↔ (64 * (w - 1) + i < n))

theorem checkMinimumWords_false_imp_not (n w : Nat)
    (h : checkMinimumWords n w = false) : ¬ minimumWords n w := by
  intro hm
  rcases hm with ⟨hpos, hlt, hge, hmin⟩
  unfold checkMinimumWords at h
  simp only [decide_eq_false_iff_not] at h
  apply h
  refine ⟨?_, hlt⟩
  split
  · rename_i hz
    have hn0 : n = 0 := by simpa using hz
    have hle1 : w ≤ 1 := hmin 1 (by omega) (by omega)
    omega
  · rename_i hnz
    have hn : n ≠ 0 := by simpa using hnz
    have hexp_pos : 0 < (n + 63) / 64 := by omega
    have hexp_ge : n ≤ 64 * ((n + 63) / 64) := by omega
    have hle : w ≤ (n + 63) / 64 := hmin ((n + 63) / 64) hexp_pos hexp_ge
    omega

theorem checkExactTailMask_false_imp_not (n w : Nat) (mask : UInt64)
    (h : checkExactTailMask n w mask = false) : ¬ exactTailMask n w mask := by
  intro hm
  unfold checkExactTailMask at h
  have hall : (List.range 64).all (fun i =>
      decide (((mask.toNat >>> i) &&& 1 = 1) ↔ (64 * (w - 1) + i < n))) = true := by
    rw [List.all_eq_true]
    intro i hi
    rw [List.mem_range] at hi
    exact decide_eq_true (hm i hi)
  rw [hall] at h
  cases h

def decodeAndValidate (raw selector : String) (params : List String) (result : String) :
    Except String ValidScalarBody := do
  let bundle ← Decode.decodeEvidence raw
  let ev ← Decode.findDefinition bundle selector
  validateDefinition ev selector params result

end Spec
end CheckedIR
