import Rsa.Residues

namespace Rsa

variable {p q i e x d a b : Nat}

theorem unique (hq : 0 < q) (inv : q*i%p = 1) (ha : a < p*q) (hb : b < p*q)
    (u : a%p = b%p) (v : a%q = b%q) : a = b := by
  obtain ⟨k, l, eq⟩ := Nat.mod_eq_mod_iff.mp u
  have ah := Nat.mod_add_div a q
  have bh := Nat.mod_add_div b q
  have same := cancel inv (c := a/q) (d := b/q)
    (Nat.mod_eq_mod_iff.mpr ⟨k, l, by omega⟩)
  rw [Nat.mod_eq_of_lt ((Nat.div_lt_iff_lt_mul hq).mpr ha),
      Nat.mod_eq_of_lt ((Nat.div_lt_iff_lt_mul hq).mpr hb)] at same
  rw [same] at ah
  omega

def garner (p q i u v : Nat) := v + q * (i * ((u + p - v%p) % p) % p)

theorem crt {u v : Nat} (hp : 0 < p) (inv : q*i%p = 1)
    (hu : u < p) (hv : v < q) :
    garner p q i u v < p*q ∧ garner p q i u v % p = u ∧ garner p q i u v % q = v := by
  unfold garner
  refine ⟨?_, ?_, by rw [Nat.add_mul_mod_self_left, Nat.mod_eq_of_lt hv]⟩
  · have := Nat.mul_le_mul_left q (Nat.mod_lt (i * ((u+p-v%p)%p)) hp)
    rw [Nat.mul_succ, Nat.mul_comm q p] at this
    omega
  · have := Nat.mod_lt v hp
    rw [Nat.add_mod, Nat.mul_mod_mod, undo inv, Nat.mod_mod, Nat.add_mod_mod,
        show v%p + (u+p-v%p) = u+p by omega, Nat.add_mod_right, Nat.mod_eq_of_lt hu]

def Exp (p e x : Nat) := e*x % (p-1) = 1

theorem expPos (h : Exp p e x) : 0 < x := by
  cases x with
  | zero => simp [Exp] at h
  | succ => omega

theorem multiple (h : Exp p e x) : e*x-1 = (p-1)*(e*x/(p-1)) := by
  have t := Nat.mod_add_div (e*x) (p-1)
  unfold Exp at h
  omega

theorem unitPower (hp : Prime p) (h : Exp p e x) (hb : b%p ≠ 0) :
    b^(e*x-1)%p = 1 := by
  rw [multiple h, Nat.pow_mul, Nat.pow_mod, fermat hp hb, Nat.one_pow,
    Nat.mod_eq_of_lt (Nat.lt_trans (by decide : 1 < 2) hp.oddSize)]

theorem invertPower (hp : Prime p) (h : Exp p e x) (he : 0 < e) (a : Nat) :
    (a^e)^x%p = a%p := by
  have pos := Nat.mul_pos he (expPos h)
  rw [← Nat.pow_mul]
  by_cases z : a%p = 0
  · rw [Nat.pow_mod, z, Nat.zero_pow pos, Nat.zero_mod]
  · have := unitPower hp h z
    calc
      _ = a^(e*x-1+1)%p := by rw [Nat.sub_add_cancel pos]
      _ = _ := by rw [Nat.pow_succ, Nat.mul_mod, this, Nat.one_mul, Nat.mod_mod]

def half (p e x a b : Nat) := ((a * b^e)^(x-1) * a * b^(e-1)) % p

theorem blinded (hp : Prime p) (h : Exp p e x) (he : 1 < e) (hb : b%p ≠ 0) (a : Nat) :
    half p e x a b = a^x%p := by
  have hx := expPos h
  have pow : e*(x-1) + (e-1) = e*x-1 := by
    have := Nat.mul_sub e x 1
    have := Nat.mul_le_mul_left e hx
    simp only [Nat.mul_one] at *
    omega
  unfold half
  rw [Nat.mul_pow, ← Nat.pow_mul,
      show a^(x-1) * b^(e*(x-1)) * a * b^(e-1) =
        (a^(x-1) * a) * (b^(e*(x-1)) * b^(e-1)) by grind,
      ← Nat.pow_succ, show (x-1).succ = x by omega, ← Nat.pow_add, pow,
      Nat.mul_mod, unitPower hp h hb, Nat.mul_one, Nat.mod_mod]

theorem textbook {j : Nat} (hp : Prime p) (h : Exp p e x) (he : 0 < e)
    (inv : b*j%p = 1) (a : Nat) : (a*b^e)^x*j%p = a^x%p := by
  rw [Nat.mul_pow, Nat.mul_assoc, Nat.mul_mod, Nat.mul_mod ((b^e)^x),
      invertPower hp h he, ← Nat.mul_mod b j p, inv, Nat.mul_one, Nat.mod_mod]

theorem zeroDraw (he : 1 < e) (hb : b%p = 0) (a x : Nat) : half p e x a b = 0 := by
  unfold half
  rw [Nat.mul_mod, Nat.pow_mod b (e-1), hb, Nat.zero_pow (by omega), Nat.zero_mod,
    Nat.mul_zero, Nat.zero_mod]

theorem zeroBaseIff (hp : Prime p) (h : Exp p e x) (he : 1 < e)
    (hb : b%p = 0) (a : Nat) : half p e x a b = a^x%p ↔ a%p = 0 := by
  rw [zeroDraw he hb]
  constructor
  · intro eq
    have rev : Exp p x e := by unfold Exp; rw [Nat.mul_comm]; exact h
    rw [← invertPower hp rev (expPos h) a, Nat.pow_mod, ← eq,
        Nat.zero_pow (by omega), Nat.zero_mod]
  · intro eq
    rw [Nat.pow_mod, eq, Nat.zero_pow (expPos h), Nat.zero_mod]

def release (n e a s : Nat) : Option Nat := if s^e%n = a then some s else none

theorem verified {s : Nat} (hp : Prime p) (hq : Prime q) (inv : q*i%p = 1)
    (he : 1 < e) (dp : Exp p e d) (dq : Exp q e d)
    (hs : s < p*q) (ok : release (p*q) e a s = some s) : s = a^d%(p*q) := by
  have pos := hp.oddSize
  have pos' := hq.oddSize
  have eq : s^e%(p*q) = a := by simpa [release] using ok
  apply unique (by omega : 0 < q) inv hs (Nat.mod_lt _ (Nat.mul_pos (by omega) (by omega)))
  · rw [Nat.mod_mul_right_mod, ← eq, Nat.pow_mod, Nat.mod_mul_right_mod,
        ← Nat.pow_mod, invertPower hp dp (by omega)]
  · rw [Nat.mod_mul_left_mod, ← eq, Nat.pow_mod, Nat.mod_mul_left_mod,
        ← Nat.pow_mod, invertPower hq dq (by omega)]

def privateResult (p q i e x y a b c : Nat) :=
  garner p q i (half p e x a b) (half q e y a c)

theorem refuseZero {y c : Nat} (hp : 0 < p) (hq : 0 < q) (inv : q*i%p = 1) (he : 1 < e)
    (bad : (b%p = 0 ∧ a%p ≠ 0) ∨ (c%q = 0 ∧ a%q ≠ 0)) :
    release (p*q) e a (privateResult p q i e x y a b c) = none := by
  unfold privateResult
  obtain ⟨_, pu, qv⟩ := crt hp inv
    (show half p e x a b < p from Nat.mod_lt _ hp)
    (show half q e y a c < q from Nat.mod_lt _ hq)
  unfold release
  split
  next ok =>
    rcases bad with ⟨z, ne⟩ | ⟨z, ne⟩
    · apply False.elim <| ne ?_
      rw [← ok, Nat.mod_mul_right_mod, Nat.pow_mod, pu, zeroDraw he z,
        Nat.zero_pow (by omega), Nat.zero_mod]
    · apply False.elim <| ne ?_
      rw [← ok, Nat.mod_mul_left_mod, Nat.pow_mod, qv, zeroDraw he z,
        Nat.zero_pow (by omega), Nat.zero_mod]
  next => rfl

theorem halfCheck (hp : Prime p) (h : Exp p e x) (he : 1 < e)
    (good : b%p ≠ 0 ∨ a%p = 0) : (half p e x a b)^e%p = a%p := by
  have eq : half p e x a b = a^x%p := by
    by_cases z : b%p = 0
    · exact (zeroBaseIff hp h he z a).mpr (good.resolve_left (by simp [z]))
    · exact blinded hp h he z a
  have rev : Exp p x e := by unfold Exp; rw [Nat.mul_comm]; exact h
  rw [eq, ← Nat.pow_mod, invertPower hp rev (expPos h)]

theorem sign {y c : Nat} (hp : Prime p) (hq : Prime q) (inv : q*i%p = 1)
    (he : 1 < e) (dx : Exp p e x) (dy : Exp q e y) (ha : a < p*q)
    (gp : b%p ≠ 0 ∨ a%p = 0) (gq : c%q ≠ 0 ∨ a%q = 0) :
    release (p*q) e a (privateResult p q i e x y a b c) =
      some (privateResult p q i e x y a b c) := by
  have pos := hp.oddSize
  have pos' := hq.oddSize
  unfold privateResult
  obtain ⟨_, pu, qv⟩ := crt (by omega : 0 < p) inv
    (show half p e x a b < p from Nat.mod_lt _ (by omega))
    (show half q e y a c < q from Nat.mod_lt _ (by omega))
  unfold release
  split
  · rfl
  next ne =>
    apply False.elim <| ne ?_
    apply unique (by omega : 0 < q) inv (Nat.mod_lt _ (Nat.mul_pos (by omega) (by omega))) ha
    · rw [Nat.mod_mul_right_mod, Nat.pow_mod, pu, halfCheck hp dx he gp]
    · rw [Nat.mod_mul_left_mod, Nat.pow_mod, qv, halfCheck hq dy he gq]

end Rsa
