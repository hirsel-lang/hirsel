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

/-- `x` equals `2 ^ k` for some `0 ≤ k < 64`. -/
def powerOfTwo64 (x : Nat) : Prop := ∃ k, k < 64 ∧ x = 2 ^ k

/-- `r` is the compiled boolean for `p`: `1` when `p` holds and `0` when it does not. -/
def boolFor (p : Prop) (r : UInt64) : Prop := (p ∧ r = 1) ∨ (¬p ∧ r = 0)

def checkPowerOfTwo64 (x : Nat) : Bool :=
  (List.range 64).any fun k => x == 2 ^ k

theorem checkPowerOfTwo64_iff (x : Nat) : checkPowerOfTwo64 x = true ↔ powerOfTwo64 x := by
  unfold checkPowerOfTwo64 powerOfTwo64
  simp [List.any_eq_true, List.mem_range]

def checkBoolFor (p : Bool) (r : UInt64) : Bool :=
  if p then r == 1 else r == 0

theorem checkPowerOfTwo64_false_imp_not (x : Nat) (r : UInt64)
    (h : checkBoolFor (checkPowerOfTwo64 x) r = false) : ¬ boolFor (powerOfTwo64 x) r := by
  intro hb
  unfold checkBoolFor at h
  rcases hb with ⟨hp, hr⟩ | ⟨hp, hr⟩
  · rw [(checkPowerOfTwo64_iff x).mpr hp] at h
    simp [hr] at h
  · have hc : checkPowerOfTwo64 x = false := by
      cases hc : checkPowerOfTwo64 x
      · rfl
      · exact absurd ((checkPowerOfTwo64_iff x).mp hc) hp
    rw [hc] at h
    simp [hr] at h

def decodeAndValidate (raw selector : String) (params : List String) (result : String) :
    Except String ValidScalarBody := do
  let bundle ← Decode.decodeEvidence raw
  let ev ← Decode.findDefinition bundle selector
  validateDefinition ev selector params result

end Spec
end CheckedIR
