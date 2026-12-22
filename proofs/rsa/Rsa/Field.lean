import Rsa.Words
import Rsa.Residues

namespace Rsa

variable {m v n a b t : Nat}

/-- Newton iteration on the negative of the word in rsa_field. -/
def liftWord (m : Nat) : Nat → Nat
  | 0 => B - m%B
  | k+1 =>
    let z := liftWord m k
    z * (2 + m*z) % B

def newton (low : W) : Nat → W
  | 0 => low
  | k+1 =>
    let x := newton low k
    x * (2 - low*x)

theorem negativeNewton (m k : Nat) :
    BitVec.ofNat 64 (liftWord m k) = -newton (BitVec.ofNat 64 m) k := by
  induction k with
  | zero =>
    apply BitVec.eq_of_toNat_eq
    rw [liftWord, newton, BitVec.toNat_neg, BitVec.toNat_ofNat, BitVec.toNat_ofNat]
  | succ k ih =>
    have trunc (x : Nat) : BitVec.ofNat 64 (x%B) = BitVec.ofNat 64 x := by
      apply BitVec.eq_of_toNat_eq
      simp only [BitVec.toNat_ofNat, B, Nat.mod_mod]
    rw [liftWord, newton, trunc, BitVec.ofNat_mul, BitVec.ofNat_add,
      BitVec.ofNat_mul, ih]
    change (-newton (BitVec.ofNat 64 m) k) * (2 + _) = _
    grind

theorem seed (odd : m%2 = 1) : 4 ∣ 1 + m * liftWord m 0 := by
  have r : m%4 = 1 ∨ m%4 = 3 := by omega
  apply Nat.dvd_of_mod_eq_zero
  rw [liftWord, Nat.add_mod, Nat.mul_mod]
  unfold B
  rcases r with h | h <;> rw [h] <;> omega

theorem liftStep {k s : Nat} (h : s ∣ 1 + m * liftWord m k) (fit : s*s ∣ B) :
    s*s ∣ 1 + m * liftWord m (k+1) := by
  let z := liftWord m k
  have sq : s*s ∣ 1 + m * (z*(2 + m*z)) := by
    rw [show 1 + m * (z*(2 + m*z)) = (1+m*z)*(1+m*z) by grind]
    exact Nat.mul_dvd_mul h h
  apply Nat.dvd_of_mod_eq_zero
  rw [liftWord, Nat.add_mod, Nat.mul_mod, Nat.mod_mod_of_dvd _ fit,
    ← Nat.mul_mod, ← Nat.add_mod]
  exact Nat.mod_eq_zero_of_dvd sq

theorem inverseWord (odd : m%2 = 1) : (1 + m * liftWord m 5) % B = 0 := by
  have a := liftStep (seed odd) (by decide)
  have b := liftStep a (by decide)
  have c := liftStep b (by decide)
  have d := liftStep c (by decide)
  exact Nat.mod_eq_zero_of_dvd (liftStep d (by decide))

theorem radixUnit (odd : m%2 = 1) (hm : 1 < m) (n : Nat) :
    ∃ z, R n * z % m = 1 := by
  have hu : 2 * (m/2+1) % m = 1 := by
    rw [show 2 * (m/2+1) = 1+m by omega, Nat.add_mod_right, Nat.mod_eq_of_lt hm]
  refine ⟨(m/2+1)^(64*n), ?_⟩
  rw [R, B, ← Nat.pow_mul, ← Nat.mul_pow, Nat.pow_mod, hu,
    Nat.one_pow, Nat.mod_eq_of_lt hm]

/-- A multiply-accumulate column, including the previous column's carry. -/
def mac (digit : Nat) : Nat → Nat → Nat → Nat → Nat
  | 0, _, _, carry => carry
  | len+1, row, src, carry =>
    let total := row%B + src%B * digit + carry
    total%B + B * mac digit len (row/B) (src/B) (total/B)

theorem column {r s d c : Nat} (hr : r < B) (hs : s < B) (hd : d < B) (hc : c < B) :
    r + s*d + c < B*B ∧ (r + s*d + c)/B < B := by
  have := Nat.mul_le_mul (show s ≤ B-1 by unfold B at *; omega)
    (show d ≤ B-1 by unfold B at *; omega)
  unfold B at *
  omega

theorem macExact {r s d c : Nat} (hr : r < R n) (hs : s < R n) (hd : d < B) (hc : c < B) :
    mac d n r s c = r + s*d + c := by
  induction n generalizing r s c with
  | zero => simp [R] at hr hs; simp [mac, hr, hs]
  | succ n ih =>
    rw [R, Nat.pow_succ] at hr hs
    have pos : 0 < B := by decide
    have h := (column (Nat.mod_lt r pos) (Nat.mod_lt s pos) hd hc).2
    rw [mac, ih ((Nat.div_lt_iff_lt_mul pos).mpr hr) ((Nat.div_lt_iff_lt_mul pos).mpr hs) h]
    have := Nat.mod_add_div (r%B + s%B * d + c) B
    have eq := congrArg (fun x => x*d) (Nat.mod_add_div s B)
    have := Nat.mod_add_div r B
    grind

theorem rowEnd {r s d : Nat} (hr : r < R n) (hs : s < R n) (hd : d < B) :
    (r + s*d)/R n < B := by
  have pos : 0 < R n := Nat.pow_pos (by decide)
  rw [Nat.div_lt_iff_lt_mul pos, Nat.mul_comm B]
  have := Nat.mul_le_mul_left (R n) hd
  rw [Nat.mul_succ] at this
  have := Nat.mul_le_mul_right d (Nat.le_of_lt hs)
  omega

/-- Each new product row starts one word higher than its predecessor. -/
def product (a : Nat) : Nat → Nat → Nat
  | 0, _ => 0
  | k+1, b => a*(b%B) + B * product a k (b/B)

theorem productExact (a : Nat) (hb : b < R n) : product a n b = a*b := by
  induction n generalizing b with
  | zero => simp [R] at hb; simp [product, hb]
  | succ n ih =>
    rw [R, Nat.pow_succ] at hb
    rw [product, ih ((Nat.div_lt_iff_lt_mul (by decide : B > 0)).mpr hb),
      Nat.mul_left_comm B a, ← Nat.mul_add, Nat.mod_add_div]

def digit (v t : Nat) := (t%B)*v%B
def dropLow (m v t : Nat) := (t + m * digit v t)/B

theorem cancelLow (inv : (1 + m*v)%B = 0) (t : Nat) :
    B * dropLow m v t = t + m * digit v t := by
  have z : (t + m * digit v t)%B = 0 := by
    rw [digit, Nat.add_mod, Nat.mul_mod_mod, Nat.mul_left_comm m (t%B),
        Nat.mod_mul_mod, ← Nat.add_mod, show t + t*(m*v) = t*(1+m*v) by grind,
        Nat.mul_mod, inv, Nat.mul_zero, Nat.zero_mod]
  have h := Nat.mod_add_div (t + m * digit v t) B
  rw [z, Nat.zero_add] at h
  exact h

/-- Arm consumes a digit of b per row. x86 starts with t = a*b and adds no digits. -/
def rows (m v a : Nat) : Nat → Nat → Nat → Nat
  | 0, _, t => t
  | k+1, b, t => rows m v a k (b/B) (dropLow m v (t + a*(b%B)))

theorem rowsExact (inv : (1 + m*v)%B = 0) (a t : Nat) (hb : b < R n) :
    ∃ k, k < R n ∧ R n * rows m v a n b t = t + a*b + m*k := by
  induction n generalizing b t with
  | zero => simp [R] at hb; exact ⟨0, by decide, by simp [R, rows, hb]⟩
  | succ n ih =>
    rw [R, Nat.pow_succ] at hb
    have pos : 0 < B := by decide
    let u := t + a*(b%B)
    obtain ⟨k, hk, eq⟩ := ih (dropLow m v u) ((Nat.div_lt_iff_lt_mul pos).mpr hb)
    refine ⟨digit v u + B*k, ?_, ?_⟩
    · have h : digit v u < B := Nat.mod_lt _ pos
      rw [R, Nat.pow_succ']
      unfold R B at *
      omega
    · rw [R, Nat.pow_succ', rows, Nat.mul_assoc]
      change B * (R n * rows m v a n (b/B) (dropLow m v u)) = _
      rw [eq, Nat.mul_add, Nat.mul_add, cancelLow inv, Nat.mul_left_comm B a,
        Nat.mul_left_comm B m]
      have h := congrArg (fun z => a*z) (Nat.mod_add_div b B)
      unfold u
      grind

end Rsa
