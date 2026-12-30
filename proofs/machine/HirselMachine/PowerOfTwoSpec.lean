import CheckedIR.Spec

/-! The power-of-two reference and typed statement used by the `HirselMachine` example. -/

namespace HirselMachine
open CheckedIR CheckedIR.Spec

/-- `member.is_power_of_two x` returns true iff `x = 2 ^ k` for some `0 ≤ k < 64`. -/
def PowerOfTwoTyped (b : EvidenceBundle) : Prop :=
  ∀ (x : UInt64), ∃ ev vb r,
    Decode.findDefinition b "member.is_power_of_two" = .ok ev ∧
    validateDefinition ev "member.is_power_of_two" ["u64"] "bool" = .ok vb ∧
    evalValid vb [x] = .returned [r] ∧
    boolFor (powerOfTwo64 x.toNat) r

namespace PowerOfTwo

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
end HirselMachine
