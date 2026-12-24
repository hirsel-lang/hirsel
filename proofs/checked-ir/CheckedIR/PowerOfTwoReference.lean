import CheckedIR.Spec

namespace CheckedIR
namespace PowerOfTwo

open Spec

/-- The reference the compiled body must match, stated on naturals. -/
def reference (x : Nat) : UInt64 :=
  if x = 0 then 0 else if x &&& (x - 1) = 0 then 1 else 0

theorem reference_bool (x : Nat) (hx : x < 2 ^ 64) :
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

end PowerOfTwo
end CheckedIR
