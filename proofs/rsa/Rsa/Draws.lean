import Std

namespace Rsa

def zeros (p size : Nat) := (List.range size).filter (fun x => x%p == 0)

theorem countZeros {p size : Nat} (hp : 0 < p) (hs : 0 < size) :
    (zeros p size).length = (size-1)/p + 1 := by
  let xs := List.range ((size-1)/p + 1)
  have nd : (xs.map (fun x => x*p)).Nodup := by
    apply List.pairwise_map.mpr
    apply List.Pairwise.imp _ (show xs.Nodup from List.nodup_range)
    intro x y ne eq
    exact ne (Nat.eq_of_mul_eq_mul_right hp eq)
  have nd' : (zeros p size).Nodup := List.Pairwise.filter _ List.nodup_range
  have perm := (List.perm_ext_iff_of_nodup nd nd').mpr (by
    intro x
    simp only [zeros, xs, List.mem_filter, List.mem_range, List.mem_map, beq_iff_eq,
      Nat.lt_succ_iff, Nat.le_div_iff_mul_le hp]
    constructor
    · rintro ⟨i, h, rfl⟩
      exact ⟨by omega, Nat.mul_mod_left ..⟩
    · rintro ⟨lt, z⟩
      have eq := Nat.div_add_mod x p
      rw [z, Nat.add_zero, Nat.mul_comm] at eq
      exact ⟨x/p, by omega, eq⟩)
  rw [← perm.length_eq, List.length_map, List.length_range]

theorem drawBound {p s k : Nat} (h : 2^k ≤ p) (fit : k ≤ s) :
    (zeros p (2^s)).length * 2^k ≤ 2^s := by
  have pos := Nat.pow_pos (n := k) (by decide : 0 < 2)
  have hp : 0 < p := by omega
  have hs := Nat.pow_pos (n := s) (by decide : 0 < 2)
  rw [countZeros hp hs]
  obtain ⟨w, hw⟩ := Nat.pow_dvd_pow 2 fit
  have le := Nat.mul_le_mul_left ((2^s-1)/p) h
  have lt := Nat.div_mul_le_self (2^s-1) p
  have sub : (2^s-1)/p * 2^k < w * 2^k := by rw [Nat.mul_comm w, ← hw]; omega
  have := Nat.mul_le_mul_right (2^k) ((Nat.mul_lt_mul_right pos).mp sub)
  rw [Nat.mul_comm w, ← hw] at this
  exact this

def halfBytes (bits : Nat) := (bits+511)/512 * 32

/-- After the size checks and the comparison of the full product with n. -/
structure Width (bits p q : Nat) : Prop where
  range : 2048 ≤ bits ∧ bits ≤ 4096
  left : p < 2^((bits+1)/2)
  right : q < 2^((bits+1)/2)
  size : 2^(bits-1) ≤ p*q

theorem Width.swap {bits p q} (w : Width bits p q) : Width bits q p :=
  ⟨w.range, w.right, w.left, by rw [Nat.mul_comm]; exact w.size⟩

theorem lower {bits p q} (w : Width bits p q) : 2^(bits/2-1) < p := by
  have := w.range
  have lt : 2^(bits/2-1) * 2^((bits+1)/2) ≤ p*q := by
    rw [← Nat.pow_add, show bits/2-1 + (bits+1)/2 = bits-1 by omega]
    exact w.size
  apply Classical.byContradiction
  intro ng
  exact Nat.not_lt_of_ge lt (Nat.mul_lt_mul_of_le_of_lt (by omega : p ≤ 2^(bits/2-1))
    w.right (Nat.pow_pos (by decide)))

theorem widths {bits p q} (w : Width bits p q) (odd : p*q%2 = 1) :
    2^((bits+1)/2-2) < p ∧ p < 2^(8 * halfBytes bits) ∧
    2^(bits-1) < p*q ∧ p*q < 2^(16 * halfBytes bits) := by
  have := w.range
  have hi {x y : Nat} (h : Width bits x y) := Nat.lt_of_lt_of_le h.left
    (Nat.pow_le_pow_right (by decide : 0 < 2)
      (show (bits+1)/2 ≤ 8 * halfBytes bits by unfold halfBytes; omega))
  refine ⟨Nat.lt_of_le_of_lt (Nat.pow_le_pow_right (by decide : 0 < 2)
    (by omega : (bits+1)/2-2 ≤ bits/2-1)) (lower w), hi w, ?_, ?_⟩
  · have := w.size
    have even : 2^(bits-1)%2 = 0 := by
      rw [show bits-1 = bits-2+1 by omega, Nat.pow_succ, Nat.mul_mod_left]
    omega
  · rw [show 16 * halfBytes bits = 8 * halfBytes bits + 8 * halfBytes bits by omega, Nat.pow_add]
    exact Nat.mul_lt_mul_of_le_of_lt (Nat.le_of_lt (hi w)) (hi w.swap) (Nat.pow_pos (by decide))

def rate (p bits k : Nat) :=
  (zeros p (2^(16 * halfBytes bits))).length * 2^k ≤ 2^(16 * halfBytes bits)

theorem rates {bits p q} (w : Width bits p q) :
    rate p bits (bits/2-1) ∧ rate q bits (bits/2-1) := by
  have fit : bits/2-1 ≤ 16 * halfBytes bits := by unfold halfBytes; omega
  exact ⟨drawBound (Nat.le_of_lt (lower w)) fit, drawBound (Nat.le_of_lt (lower w.swap)) fit⟩

theorem rates2048 {p q} (w : Width 2048 p q) : rate p 2048 1023 ∧ rate q 2048 1023 := rates w
theorem rates3072 {p q} (w : Width 3072 p q) : rate p 3072 1535 ∧ rate q 3072 1535 := rates w
theorem rates4096 {p q} (w : Width 4096 p q) : rate p 4096 2047 ∧ rate q 4096 2047 := rates w

end Rsa
