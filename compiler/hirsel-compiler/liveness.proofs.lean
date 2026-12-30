import Hirsel.Statement

open Hirsel.Model Hirsel.Program

instance : DecidableEq (Prog UInt64) :=
  inferInstanceAs (DecidableEq (Option (Except Cause UInt64)))

theorem rem_64 (n : UInt64) : ∃ r, rem n 64 = pure r ∧ r.toNat = n.toNat % 64 := by
  have hn := n.toNat_lt
  have same : (n.toNat : Int).tmod 64 = n.toNat % 64 := Int.tmod_eq_emod_of_nonneg (by omega)
  obtain ⟨r, hr, er⟩ := rem_ok (a := n) (b := 64) (by simp) (by simp [inRange_u64, same]; omega)
  exact ⟨r, hr, by simp [same] at er; omega⟩

theorem words_for_spec (n : UInt64) : ∃ w,
    fn_local_hirsel_compiler_0_liveness_words_for n = pure w ∧
      w.toNat = max 1 ((n.toNat + 63) / 64) := by
  have hn := n.toNat_lt
  obtain ⟨q, hq, eq⟩ := div_ok (a := n) (b := 64) (by simp) (by simp [inRange_u64]; omega)
  obtain ⟨r, hr, er⟩ := rem_64 n
  simp at eq
  obtain ⟨s, hs, es⟩ := add_ok (a := q) (b := 1) (by simp [inRange_u64]; omega)
  simp at es
  simp only [fn_local_hirsel_compiler_0_liveness_words_for, hq, hr, hs, pure_bind]
  by_cases h : r = 0
  · by_cases z : q = 0
    · exact ⟨1, by simp [h, z], by simp [← UInt64.toNat_inj] at *; omega⟩
    · exact ⟨q, by simp [h, z], by simp [← UInt64.toNat_inj] at *; omega⟩
  · by_cases z : s = 0
    · simp [← UInt64.toNat_inj] at *; omega
    · exact ⟨s, by simp [h, z], by simp [← UInt64.toNat_inj] at *; omega⟩

/-- Every pair of a used count and a bit, checked by the kernel. -/
theorem mask_table : ∀ u : Fin 64, ∀ b : Fin 64,
    ∃ one mask bit : UInt64, shl (1 : UInt64) (UInt64.ofNat u.val) = pure one ∧
      sub one 1 = pure mask ∧ shr mask (UInt64.ofNat b.val) = pure bit ∧
      (bitAnd bit 1 == 1) = decide (b.val < u.val) := by
  intro u b
  refine ⟨1 <<< UInt64.ofNat u.val, 1 <<< UInt64.ofNat u.val - 1,
    (1 <<< UInt64.ofNat u.val - 1) >>> UInt64.ofNat b.val, ?_⟩
  revert u b
  decide +kernel

theorem full_table : ∀ b : Fin 64, ∃ bit : UInt64,
    shr (18446744073709551615 : UInt64) (UInt64.ofNat b.val) = pure bit ∧
      (bitAnd bit 1 == 1) = true := by
  intro b
  refine ⟨18446744073709551615 >>> UInt64.ofNat b.val, ?_⟩
  revert b
  decide +kernel

theorem Hirsel.Proof.local_hirsel_compiler_0.liveness.the_tail_mask_marks_the_names :
    Hirsel.Statement.local_hirsel_compiler_0.liveness.the_tail_mask_marks_the_names := by
  intro n bit
  have hn := n.toNat_lt
  obtain ⟨w, hw, e⟩ := words_for_spec n
  obtain ⟨p, hp, ep⟩ := sub_ok (a := w) (b := 1) (by simp [inRange_u64]; omega)
  simp at ep
  obtain ⟨q, hq, eq⟩ := mul_ok (a := p) (b := 64) (by simp [inRange_u64]; omega)
  simp at eq
  obtain ⟨u, hu, eu⟩ := sub_ok (a := n) (b := q) (by simp [inRange_u64]; omega)
  simp at eu
  obtain ⟨b, hb, eb⟩ := rem_64 bit
  obtain ⟨t, ht, et⟩ := add_ok (a := q) (b := b) (by simp [inRange_u64]; omega)
  simp at et
  have hb64 : b.toNat < 64 := by omega
  have bb : UInt64.ofNat b.toNat = b := by simp
  simp only [fn_local_hirsel_compiler_0_liveness_the_tail_mask_marks_the_names,
    fn_local_hirsel_compiler_0_liveness_tail_mask, hw, hp, hq, hu, hb, ht, pure_bind]
  by_cases full : 64 ≤ u.toNat
  · obtain ⟨x, hx, ex⟩ := full_table ⟨b.toNat, hb64⟩
    have g : ge u 64 = true := by simp; omega
    have l : lt t n = true := by simp; omega
    simp only [bb] at hx
    simp [g, l, hx, ex, Holds, RuleResult.okResult]
  · obtain ⟨one, mask, x, h1, h2, h3, ex⟩ := mask_table ⟨u.toNat, by omega⟩ ⟨b.toNat, hb64⟩
    have g : ge u 64 = false := by rw [Bool.eq_false_iff]; simp; omega
    obtain ⟨k, hk, ek⟩ := narrow_ok (β := UInt64) (a := u) (by simp [inRange_u64]; omega)
    have ku : k = UInt64.ofNat u.toNat := by simp [← UInt64.toNat_inj] at *; omega
    have l : lt t n = decide (b.toNat < u.toNat) := by
      rw [Bool.eq_iff_iff]; simp; omega
    simp only [bb] at h3
    simp only [← ku] at h1
    simp [g, l, hk, h1, h2, h3, ex, Holds, RuleResult.okResult]
