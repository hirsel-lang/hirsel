import Std

namespace Rsa

abbrev W := BitVec 64
abbrev B : Nat := 2 ^ 64

def plus (x y : W) (c : Nat) : W × Nat :=
  let s := x + y + BitVec.ofNat 64 c
  (s, if ((x &&& y) ||| ((x ||| y) &&& ~~~s)).msb then 1 else 0)

def minus (a y : W) (c : Nat) : W × Nat :=
  let x := ~~~a
  let d := 0 - 1 - x - y - BitVec.ofNat 64 c
  (d, if ((x &&& y) ||| ((x ||| y) &&& d)).msb then 1 else 0)

theorem plusWord (x y : W) (c : Nat) (hc : c ≤ 1) :
    (plus x y c).1.toNat + B * (plus x y c).2 = x.toNat + y.toNat + c ∧
    (plus x y c).2 ≤ 1 := by
  have := x.isLt
  have := y.isLt
  simp only [plus, BitVec.msb_or, BitVec.msb_and, BitVec.msb_not]
  simp only [BitVec.msb_eq_decide,
    BitVec.toNat_add, BitVec.toNat_ofNat, Bool.and_eq_true, Bool.or_eq_true,
    decide_eq_true_eq, Bool.not_eq_true', decide_eq_false_iff_not]
  split <;> unfold B <;> omega

theorem minusWord (x y : W) (c : Nat) (hc : c ≤ 1) :
    (minus x y c).1.toNat + y.toNat + c = x.toNat + B * (minus x y c).2 ∧
    (minus x y c).2 ≤ 1 := by
  have := x.isLt
  have := y.isLt
  have diff : (0 - 1 - ~~~x) = x := by rw [BitVec.not_eq_neg_add]; grind
  simp only [minus, diff, BitVec.msb_or, BitVec.msb_and, BitVec.msb_not]
  simp only [BitVec.msb_eq_decide,
    BitVec.toNat_sub, BitVec.toNat_ofNat, Bool.and_eq_true, Bool.or_eq_true,
    decide_eq_true_eq, Bool.not_eq_true', decide_eq_false_iff_not]
  split <;> unfold B <;> omega

def chain (step : W → W → Nat → W × Nat) : Nat → Nat → Nat → Nat → Nat × Nat
  | 0, _, _, c => (0, c)
  | n+1, x, y, c =>
    let l := step (BitVec.ofNat 64 x) (BitVec.ofNat 64 y) c
    let h := chain step n (x / B) (y / B) l.2
    (l.1.toNat + B * h.1, h.2)

abbrev R (n : Nat) := B ^ n

theorem chainBound (step : W → W → Nat → W × Nat) (n x y c : Nat) :
    (chain step n x y c).1 < R n := by
  induction n generalizing x y c with
  | zero => simp [chain, R]
  | succ n ih =>
    let l := step (BitVec.ofNat 64 x) (BitVec.ofNat 64 y) c
    have := ih (x / B) (y / B) l.2
    have := l.1.isLt
    change l.1.toNat + B * (chain step n (x/B) (y/B) l.2).1 < B ^ (n + 1)
    rw [Nat.pow_succ']
    unfold R B at *
    omega

theorem plusChain {n x y c : Nat} (hx : x < R n) (hy : y < R n) (hc : c ≤ 1) :
    (chain plus n x y c).1 + R n * (chain plus n x y c).2 = x + y + c ∧
    (chain plus n x y c).2 ≤ 1 := by
  induction n generalizing x y c with
  | zero => simp [R] at hx hy; simp [chain, R, hx, hy, hc]
  | succ n ih =>
    rw [R, Nat.pow_succ] at hx hy
    obtain ⟨hl, hc'⟩ := plusWord (BitVec.ofNat 64 x) (BitVec.ofNat 64 y) c hc
    obtain ⟨hh, ht⟩ := ih ((Nat.div_lt_iff_lt_mul (by decide : B > 0)).2 hx)
      ((Nat.div_lt_iff_lt_mul (by decide : B > 0)).2 hy) hc'
    refine ⟨?_, ht⟩
    rw [R, Nat.pow_succ', Nat.mul_assoc]
    simp only [chain, R, BitVec.toNat_ofNat] at *
    unfold B at *
    omega

theorem minusChain {n x y c : Nat} (hx : x < R n) (hy : y < R n) (hc : c ≤ 1) :
    (chain minus n x y c).1 + y + c = x + R n * (chain minus n x y c).2 ∧
    (chain minus n x y c).2 ≤ 1 := by
  induction n generalizing x y c with
  | zero => simp [R] at hx hy; simp [chain, R, hx, hy, hc]
  | succ n ih =>
    rw [R, Nat.pow_succ] at hx hy
    obtain ⟨hl, hc'⟩ := minusWord (BitVec.ofNat 64 x) (BitVec.ofNat 64 y) c hc
    obtain ⟨hh, ht⟩ := ih ((Nat.div_lt_iff_lt_mul (by decide : B > 0)).2 hx)
      ((Nat.div_lt_iff_lt_mul (by decide : B > 0)).2 hy) hc'
    refine ⟨?_, ht⟩
    rw [R, Nat.pow_succ', Nat.mul_assoc]
    simp only [chain, R, BitVec.toNat_ofNat] at *
    unfold B at *
    omega

def restore (n d m flag : Nat) :=
  (chain plus n d (if flag = 1 then m else 0) 0).1

theorem restored {n d m f : Nat} (hd : d < R n) (hm : m < R n) :
    restore n d m f = (d + (if f = 1 then m else 0)) % R n := by
  have fit : (if f = 1 then m else 0) < R n := by split <;> omega
  have h := (plusChain hd fit (Nat.le_succ 0)).1
  unfold restore
  rw [← Nat.add_zero (d + _), ← h, Nat.add_mul_mod_self_left,
    Nat.mod_eq_of_lt (chainBound ..)]

def rsaSub (n m a b : Nat) :=
  let d := chain minus n a b 0
  restore n d.1 m d.2

theorem subReduced {n m a b : Nat} (hm : m < R n) (ha : a < m) (hb : b < m) :
    rsaSub n m a b = (a + m - b) % m := by
  obtain ⟨h, hf⟩ := minusChain (Nat.lt_trans ha hm) (Nat.lt_trans hb hm) (Nat.le_succ 0)
  have := chainBound minus n a b 0
  unfold rsaSub
  rw [restored (chainBound ..) hm]
  split
  next e =>
    rw [e, Nat.mul_one] at h
    rw [show (chain minus n a b 0).1 + m = (a+m-b) + R n by omega,
      Nat.add_mod_right, Nat.mod_eq_of_lt (by omega : a+m-b < R n),
      Nat.mod_eq_of_lt (by omega : a+m-b < m)]
  next e =>
    rw [show (chain minus n a b 0).2 = 0 by omega, Nat.mul_zero] at h
    rw [Nat.add_zero, Nat.mod_eq_of_lt this, show a+m-b = (chain minus n a b 0).1 + m by omega,
      Nat.add_mod_right, Nat.mod_eq_of_lt (by omega)]

def finish (n m low high : Nat) :=
  let d := chain minus n low m 0
  restore n d.1 m (if high = 0 then d.2 else 0)

theorem finishReduced {n m low high : Nat} (hm : m < R n) (hl : low < R n)
    (bound : low + R n * high < 2*m) :
    finish n m low high = (low + R n * high) % m := by
  obtain ⟨h, hf⟩ := minusChain hl hm (Nat.le_succ 0)
  have := chainBound minus n low m 0
  have ht : high < 2 := by
    apply Classical.byContradiction
    intro ng
    have := Nat.mul_le_mul_left (R n) (show 2 ≤ high by omega)
    omega
  unfold finish
  rw [restored (chainBound ..) hm]
  by_cases e : high = 0
  · rw [e, Nat.mul_zero, Nat.add_zero] at bound
    simp only [e, Nat.mul_zero, Nat.add_zero, ↓reduceIte]
    split
    next f =>
      rw [f, Nat.mul_one] at h
      rw [show (chain minus n low m 0).1 + m = low + R n by omega,
        Nat.add_mod_right, Nat.mod_eq_of_lt hl, Nat.mod_eq_of_lt (by omega : low < m)]
    next f =>
      rw [show (chain minus n low m 0).2 = 0 by omega, Nat.mul_zero] at h
      rw [Nat.add_zero, Nat.mod_eq_of_lt this, Nat.mod_eq_sub_mod (by omega : m ≤ low),
        Nat.mod_eq_of_lt (by omega : low-m < m)]
      omega
  · rw [show high = 1 by omega, Nat.mul_one] at bound ⊢
    have f : (chain minus n low m 0).2 = 1 := by
      apply Classical.byContradiction
      intro ng
      rw [show (chain minus n low m 0).2 = 0 by omega, Nat.mul_zero] at h
      omega
    rw [f, Nat.mul_one] at h
    simp only [show (1:Nat) ≠ 0 by decide, show (0:Nat) ≠ 1 by decide, ↓reduceIte, Nat.add_zero]
    rw [Nat.mod_eq_of_lt this, Nat.mod_eq_sub_mod (by omega : m ≤ low + R n),
      Nat.mod_eq_of_lt (by omega : low + R n - m < m)]
    omega

def rsaAdd (n m a b : Nat) :=
  let s := chain plus n a b 0
  finish n m s.1 s.2

theorem addReduced {n m a b : Nat} (hm : m < R n) (ha : a < m) (hb : b < m) :
    rsaAdd n m a b = (a + b) % m := by
  have h := (plusChain (Nat.lt_trans ha hm) (Nat.lt_trans hb hm) (Nat.le_succ 0)).1
  unfold rsaAdd
  rw [finishReduced hm (chainBound ..) (by omega), h, Nat.add_zero]

end Rsa
