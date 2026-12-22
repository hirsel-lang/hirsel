import Rsa.Montgomery

namespace Rsa

variable {m n a b k t d : Nat}

theorem mask (w : W) (f : Nat) (bit : f ≤ 1) :
    w &&& (0 - BitVec.ofNat 64 f) = if f = 1 then w else 0 := by
  have : f = 0 ∨ f = 1 := by omega
  rcases this with rfl | rfl
  · simp
  · rw [show (0 : W) - BitVec.ofNat 64 1 = BitVec.allOnes 64 by decide]
    simp only [BitVec.and_allOnes, ↓reduceIte]

/-- Add one source row, retaining all scratch words above the row. -/
def addRow (n t a d : Nat) :=
  mac d n (t%R n) a 0 + R n * (t/R n)

theorem addRowExact (ha : a < R n) (hd : d < B) (t : Nat) :
    addRow n t a d = t + a*d := by
  rw [addRow, macExact (Nat.mod_lt _ (Nat.pow_pos (by decide))) ha hd (by decide),
    Nat.add_zero, Nat.add_right_comm, Nat.mod_add_div]

/-- x86 advances one word through the product after each row. -/
def school (n a : Nat) : Nat → Nat → Nat → Nat
  | 0, _, t => t
  | k+1, b, t =>
    let u := mac (b%B) n t a 0
    u%B + B * school n a k (b/B) (u/B)

theorem schoolExact (ha : a < R n) (hb : b < R k) (ht : t < R n) :
    school n a k b t = t + a*b := by
  induction k generalizing b t with
  | zero => simp [R] at hb; simp [school, hb]
  | succ k ih =>
    have pos : 0 < B := by decide
    rw [R, Nat.pow_succ] at hb
    have d := Nat.mod_lt b pos
    have next : (t+a*(b%B))/B < R n := by
      have := rowEnd ht ha d
      rw [Nat.div_lt_iff_lt_mul (show 0 < R n from Nat.pow_pos (by decide))] at this
      rw [Nat.div_lt_iff_lt_mul pos, Nat.mul_comm (R n) B]
      exact this
    rw [school, macExact ht ha d (by decide), Nat.add_zero,
      ih ((Nat.div_lt_iff_lt_mul pos).mpr hb) next, Nat.mul_add,
      ← Nat.add_assoc, Nat.mod_add_div, Nat.mul_left_comm B a,
      Nat.add_assoc, ← Nat.mul_add, Nat.mod_add_div]

def wordRows (n m v a : Nat) : Nat → Nat → Nat → Nat
  | 0, _, t => t
  | k+1, b, t =>
    let u := addRow n t a (b%B)
    let w := addRow n u m (digit v u)
    wordRows n m v a k (b/B) (w/B)

theorem wordRowsExact (ha : a < R n) (hm : m < R n) (v k b t : Nat) :
    wordRows n m v a k b t = rows m v a k b t := by
  induction k generalizing b t with
  | zero => rfl
  | succ k ih =>
    have pos : 0 < B := by decide
    simp only [wordRows, addRowExact ha (Nat.mod_lt b pos),
      addRowExact hm (show digit v (t + a*(b%B)) < B from Nat.mod_lt _ pos),
      ih, rows, dropLow]

theorem kernels (f : Field n m) (ha : a < R n) (hb : b < R n) :
    wordRows n m (liftWord m 5) 0 n 0 (school n a n b 0) = raw .x86 n m a b ∧
    wordRows n m (liftWord m 5) a n b 0 = raw .arm n m a b := by
  have pos : 0 < R n := Nat.pow_pos (by decide)
  rw [wordRowsExact pos f.fit, wordRowsExact ha f.fit, schoolExact ha hb pos,
    Nat.zero_add, raw, raw, productExact a hb]
  exact ⟨rfl, rfl⟩

theorem productInverse (hn : 0 < n) (k : Nat) : liftWord (R n-1) k = 1 := by
  have lo : R n % B = 0 := by
    obtain ⟨i, rfl⟩ := Nat.exists_eq_succ_of_ne_zero (show n ≠ 0 by omega)
    rw [R, Nat.pow_succ, Nat.mul_mod_left]
  have pos : 0 < R n := Nat.pow_pos (by decide)
  induction k with
  | zero => rw [liftWord]; unfold B at *; omega
  | succ k ih => rw [liftWord, ih, Nat.one_mul, Nat.mul_one]; unfold B at *; omega

end Rsa
