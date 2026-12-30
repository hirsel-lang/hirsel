import Hirsel.Statement

open Hirsel.Model Hirsel.Program

instance : DecidableEq (Prog UInt64) :=
  inferInstanceAs (DecidableEq (Option (Except Cause UInt64)))

theorem shift_table : ∀ k : Fin 64, ∃ s : UInt64,
    shl (1 : UInt64) (UInt64.ofNat k.val) = pure s ∧ s.toNat = 2 ^ k.val := by
  intro k
  refine ⟨1 <<< UInt64.ofNat k.val, ?_⟩
  revert k
  decide +kernel

theorem shift_value (k : UInt64) (h : k.toNat < 64) : ∃ s : UInt64,
    shl (1 : UInt64) k = pure s ∧ s.toNat = 2 ^ k.toNat := by
  simpa using shift_table ⟨k.toNat, h⟩

theorem search_loop (x : UInt64) : ∀ (ks : List UInt64) (found : Bool), (∀ k ∈ ks, k.toNat < 64) →
    (forIn (m := Prog) ks found fun k found =>
      if (!found) = true then do
        let s ← shl (1 : UInt64) k
        pure (ForInStep.yield (x == s))
      else pure (ForInStep.yield true)) =
      pure (found || ks.any fun k => decide (x.toNat = 2 ^ k.toNat)) := by
  intro ks
  induction ks with
  | nil => intro found _; simp
  | cons k ks ih =>
    intro found h
    obtain ⟨s, hs, es⟩ := shift_value k (h k (by simp))
    have rest := fun f => ih f (fun j hj => h j (by simp [hj]))
    have same : (x == s) = decide (x.toNat = 2 ^ k.toNat) := by
      rw [Bool.eq_iff_iff]; simp [← es, UInt64.toNat_inj]
    cases found
    · simp only [List.forIn_cons, Bool.not_false, ite_true, hs, pure_bind, same, rest]; simp
    · simp only [List.forIn_cons, Bool.not_true, Bool.false_eq_true, ite_false, pure_bind, rest]; simp

theorem power_iff (x : UInt64) (h0 : x.toNat ≠ 0) :
    x.toNat &&& (x.toNat - 1) = 0 ↔ ∃ k ∈ range (0 : UInt64) 64, x.toNat = 2 ^ k.toNat := by
  rw [Nat.and_sub_one_eq_zero_iff_isPowerOfTwo h0]
  constructor
  · rintro ⟨k, hk⟩
    have lt : k < 64 := Nat.lt_of_not_le fun hge => by
      have := Nat.pow_le_pow_right (n := 2) (by omega) hge
      have := x.toNat_lt; omega
    have same : (UInt64.ofNat k).toNat = k := by simp; omega
    exact ⟨UInt64.ofNat k, by rw [mem_range]; simp only [toInt_u64, same]; simp; omega, by rw [same, hk]⟩
  · rintro ⟨k, _, hk⟩; exact ⟨k.toNat, hk⟩

theorem Hirsel.Proof.local_hirsel_compiler_0.member.powers_of_two_are_exactly_the_shifts :
    Hirsel.Statement.local_hirsel_compiler_0.member.powers_of_two_are_exactly_the_shifts := by
  intro x
  have loop := search_loop x (range 0 64) false (by
    intro k hk; rw [mem_range] at hk; simp at hk; omega)
  have power : fn_local_hirsel_compiler_0_member_is_power_of_two x =
      pure ((range (0 : UInt64) 64).any fun k => decide (x.toNat = 2 ^ k.toNat)) := by
    by_cases h0 : x = 0
    · subst h0
      have none : ((range (0 : UInt64) 64).any fun k => decide ((0 : UInt64).toNat = 2 ^ k.toNat)) = false := by
        simp [Nat.ne_of_lt (Nat.two_pow_pos _)]
      rw [none]; simp [fn_local_hirsel_compiler_0_member_is_power_of_two]
    · have n0 : x.toNat ≠ 0 := fun e => h0 (by simpa [← UInt64.toNat_inj] using e)
      have hx := x.toNat_lt
      obtain ⟨p, hp, ep⟩ := sub_ok (a := x) (b := 1) (by simp [inRange_u64]; omega)
      simp at ep
      have bits : (bitAnd x p == 0) = decide (x.toNat &&& (x.toNat - 1) = 0) := by
        have less : p.toNat = x.toNat - 1 := by omega
        have whole : bitAnd x p = x &&& p := and_mask64 (α := UInt64) (UInt64.toNat_lt _)
        rw [Bool.eq_iff_iff]
        simp [whole, ← UInt64.toNat_inj, less]
      have any_ : ((range (0 : UInt64) 64).any fun k => decide (x.toNat = 2 ^ k.toNat)) =
          decide (x.toNat &&& (x.toNat - 1) = 0) := by
        rw [Bool.eq_iff_iff, decide_eq_true_eq, power_iff x n0]; simp
      simp [fn_local_hirsel_compiler_0_member_is_power_of_two, h0, hp, bits, any_]
  unfold fn_local_hirsel_compiler_0_member_powers_of_two_are_exactly_the_shifts
  simp only [Bool.false_or] at loop
  simp_all [Holds, RuleResult.okResult]
