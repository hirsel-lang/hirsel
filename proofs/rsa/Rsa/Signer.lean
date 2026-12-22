import Rsa.Program

namespace Rsa

variable {bits n m p q a b c e d x y i : Nat}

/-- The length test followed by the top-word test in rsa_load.
    'top' is the value of the excess bits in that word. -/
theorem componentLimit {len : Nat} (bytes : 16*len ≤ (bits+15)/16*16)
    (fits : p < 2^(8*len))
    (top : let w := (bits+1)/2
           w%64 ≠ 0 → p / 2^w % 2^(64-w%64) = 0) : p < 2^((bits+1)/2) := by
  let w := (bits+1)/2
  change p < 2^w
  by_cases z : w%64 = 0
  · exact Nat.lt_of_lt_of_le fits (Nat.pow_le_pow_right (by decide)
      (by unfold w at *; omega))
  · have h := top z
    have pos := Nat.pow_pos (n := w) (by decide : 0 < 2)
    have small : p / 2^w < 2^(64-w%64) := by
      rw [Nat.div_lt_iff_lt_mul pos, ← Nat.pow_add]
      exact Nat.lt_of_lt_of_le fits (Nat.pow_le_pow_right (by decide)
        (by unfold w at *; omega))
    change p / 2^w % 2^(64-w%64) = 0 at h
    rw [Nat.mod_eq_of_lt small] at h
    simpa using (Nat.div_lt_iff_lt_mul pos).mp (show p / 2^w < 1 by omega)

def wide (s : Schedule) (n m a : Nat) :=
  rsaReduce s n m (a/R n) (a%R n) (enc n m (R n))

theorem wideExact (s : Schedule) (f : Field n m) (ha : a < R (n+n)) :
    wide s n m a = enc n m a := by
  have pos : 0 < R n := Nat.pow_pos (by decide)
  rw [R, Nat.pow_add] at ha
  rw [wide, reduceWide s f ((Nat.div_lt_iff_lt_mul pos).mpr ha) (Nat.mod_lt _ pos),
    Nat.mul_comm, Nat.div_add_mod]

def halfOp (s : Schedule) (n m a b : Nat) (pub priv : Program) :=
  runHalf s n m (wide s n m a) (wide s n m b) pub priv

def candidate (s : Schedule) (n p q i a b c : Nat) (pub dp dq : Program) :=
  let v := mul s n q (halfOp s n q a c pub dq) (one n)
  let u := halfOp s n p a b pub dp
  let z := mul s n p v (enc n p (R n))
  let h := mul s n p (rsaSub n p u z) i
  chain plus (n+n) v (mul s (n+n) (R (n+n)-1) h q) 0

def check (s : Schedule) (n m a value : Nat) (pub : Program) :=
  if publicOp s n m value pub = a then some value else none

structure Inputs (n p q i a b c : Nat) : Prop where
  len : 0 < n
  left : Field n p
  right : Field n q
  modulus : Field (n+n) (p*q)
  inverse : q*i%p = 1
  reduced : i < p
  message : a < p*q
  first : b < R (n+n)
  second : c < R (n+n)

variable {pub dp dq : Program}

theorem candidateExact (s : Schedule) (h : Inputs n p q i a b c)
    (he : 1 < e) (ep : exponent pub 0 = e-1)
    (xp : exponent dp 0 = x-1) (yp : exponent dq 0 = y-1) :
    candidate s n p q i a b c pub dp dq = (privateResult p q i e x y a b c, 0) := by
  have fit := Nat.lt_trans h.message h.modulus.fit
  dsimp only [candidate, halfOp]
  rw [wideExact s h.left fit, wideExact s h.right fit, wideExact s h.left h.first,
    wideExact s h.right h.second, halfExact s h.left _ _ he ep xp,
    halfExact s h.right _ _ he ep yp, (oneExact h.right).1, decode s h.right _ h.right.large,
    Nat.mul_one, Nat.mod_eq_of_lt (show half q e y a c < q from Nat.mod_lt _ h.right.pos)]
  exact recombineExact s h.len h.left h.right.fit h.reduced h.inverse
    (show half p e x a b < p from Nat.mod_lt _ h.left.pos)
    (show half q e y a c < q from Nat.mod_lt _ h.right.pos)

theorem signer (s : Schedule) (h : Inputs n p q i a b c)
    (hp : Prime p) (hq : Prime q) (he : 1 < e)
    (dx : Exp p e x) (dy : Exp q e y) (lp : Exp p e d) (lq : Exp q e d)
    (ep : exponent pub 0 = e-1) (xp : exponent dp 0 = x-1) (yp : exponent dq 0 = y-1) :
    check s (n+n) (p*q) a (candidate s n p q i a b c pub dp dq).1 pub =
      if (b%p = 0 ∧ a%p ≠ 0) ∨ (c%q = 0 ∧ a%q ≠ 0) then none else some (a^d%(p*q)) := by
  have bound : privateResult p q i e x y a b c < p*q :=
    (crt h.left.pos h.inverse (show half p e x a b < p from Nat.mod_lt _ h.left.pos)
      (show half q e y a c < q from Nat.mod_lt _ h.right.pos)).1
  rw [candidateExact s h he ep xp yp]
  change check s (n+n) (p*q) a (privateResult p q i e x y a b c) pub = _
  rw [check, publicExact s h.modulus bound he ep]
  change release (p*q) e a (privateResult p q i e x y a b c) = _
  split
  next bad => exact refuseZero h.left.pos h.right.pos h.inverse he bad
  next good =>
    have ok := sign hp hq h.inverse he dx dy h.message
      (b := b) (c := c) (by grind) (by grind)
    exact ok.trans (congrArg some (verified hp hq h.inverse he lp lq bound ok))

end Rsa
