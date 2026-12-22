import Rsa.Montgomery
import Rsa.Private
import Rsa.Draws

namespace Rsa

variable {m n a b p q e x i : Nat}

theorem radixBits (n : Nat) : R n = 2^(64*n) := (Nat.pow_mul 2 64 n).symm

theorem productField (hn : 0 < n) : Field (n+n) (R (n+n)-1) := by
  have two : 2 < R (n+n) := by
    rw [radixBits]
    exact Nat.pow_lt_pow_right (a := 2) (m := 1) (by decide) (by omega)
  have even : R (n+n)%2 = 0 := by
    rw [radixBits, show 64*(n+n) = 64*(n+n)-1+1 by omega, Nat.pow_succ, Nat.mul_mod_left]
  exact ⟨by omega, by omega, by omega⟩

theorem productBounds (hn : 0 < n) (ha : a < R n) (hb : b < R n) :
    a < R (n+n) ∧ b < R (n+n)-1 ∧ a*b < R (n+n)-1 := by
  have h : 1 < R n := Nat.one_lt_pow (by omega) (by decide)
  have h1 := Nat.mul_le_mul_left (R n) h
  have h2 := Nat.mul_le_mul_right (R n) ha
  have h3 := Nat.mul_le_mul_left a (Nat.le_of_lt hb)
  rw [Nat.mul_succ] at h1
  rw [Nat.succ_mul] at h2
  rw [R, Nat.pow_add]
  unfold R at *
  omega

theorem fullProduct (s : Schedule) (hn : 0 < n) (ha : a < R n) (hb : b < R n) :
    mul s (n+n) (R (n+n)-1) a b = a*b := by
  obtain ⟨ha', hb', ht⟩ := productBounds hn ha hb
  have f := productField hn
  have rad : R (n+n) % (R (n+n)-1) = 1 := by
    have := f.large
    rw [Nat.mod_eq_sub_mod (Nat.sub_le ..), show R (n+n) - (R (n+n)-1) = 1 by omega,
      Nat.mod_eq_of_lt f.large]
  have z : a*b%(R (n+n)-1) = R (n+n)*(a*b)%(R (n+n)-1) := by
    rw [Nat.mul_mod (R (n+n)), rad, Nat.one_mul, Nat.mod_mod]
  exact (mulValue s f ha' hb' z).trans (Nat.mod_eq_of_lt ht)

theorem checkInverse (s : Schedule) (f : Field n p) (hq : q < R n) (hi : i < p) :
    mul s n p q i = mul s n p 1 1 ↔ q*i%p = 1 := by
  obtain ⟨_, eq⟩ := mulSpec s f hq hi
  obtain ⟨lt, oneEq⟩ := mulSpec s f (Nat.lt_trans f.large f.fit) f.large
  rw [Nat.one_mul, Nat.mod_eq_of_lt f.large] at oneEq
  constructor
  · intro h
    rw [← eq, h, oneEq]
  · intro h
    exact (mulValue s f hq hi (h.trans oneEq.symm)).trans (Nat.mod_eq_of_lt lt)

/-- Both rsa_exponent inputs are word arrays. The high spill is added separately. -/
theorem exponentCalls {bits k : Nat} (w : Width bits p q)
    (len : n = halfBytes bits / 8) (shift : k ≤ 63)
    (split : p-1 = 2^k * m) (odd : m%2 = 1) (a b : Nat) (s : Schedule) :
    Field n m ∧ mul s n m (a%R n) 1 < m ∧
    mul s n m ((mul s n m (a%R n) 1 + b)%R n) 1 < m := by
  have := w.range
  have lo := lower w
  have hk := Nat.pow_le_pow_right (by decide : 0 < 2) (show k ≤ bits/2-2 by omega)
  have h : 2^k < p-1 := by
    rw [show bits/2-1 = bits/2-2+1 by omega, Nat.pow_succ] at lo
    have := Nat.pow_pos (n := k) (by decide : 0 < 2)
    omega
  have big : 1 < m := by
    rw [split] at h
    exact (Nat.mul_lt_mul_left (Nat.pow_pos (by decide : 0 < 2))).mp
      (by rw [Nat.mul_one]; exact h)
  have hi := Nat.lt_of_lt_of_le w.left (Nat.pow_le_pow_right (by decide : 0 < 2)
    (show (bits+1)/2 ≤ 64*n by rw [len]; unfold halfBytes; omega))
  have small := Nat.mul_le_mul_right m (Nat.pow_pos (n := k) (by decide : 0 < 2))
  rw [Nat.one_mul] at small
  have f : Field n m := ⟨odd, big, by rw [radixBits]; omega⟩
  have pos : 0 < R n := Nat.pow_pos (by decide)
  exact ⟨f, (mulSpec s f (Nat.mod_lt _ pos) big).1, (mulSpec s f (Nat.mod_lt _ pos) big).1⟩

theorem encodedSub (f : Field n m) (a b : Nat) :
    rsaSub n m (enc n m a) (enc n m b) = enc n m ((a + m - b%m) % m) := by
  rw [subReduced f.fit (encSmall f _) (encSmall f _), enc, enc, enc, Nat.mod_mul_mod]
  have lt := Nat.mod_lt b f.pos
  have lt' := Nat.mod_lt (b*R n) f.pos
  have eq : ((a + m - b%m) * R n + b*R n)%m = a*R n%m := by
    rw [Nat.add_mod, ← Nat.mod_mul_mod b, ← Nat.add_mod, ← Nat.add_mul,
        Nat.sub_add_cancel (by omega), Nat.add_mul, Nat.add_mul_mod_self_left]
  have eq' : (a*R n%m + m - b*R n%m + b*R n)%m = a*R n%m := by
    rw [← Nat.add_mod_mod _ (b*R n) m, Nat.sub_add_cancel (by omega),
        Nat.add_mod_right, Nat.mod_mod]
  obtain ⟨k, l, h⟩ := Nat.mod_eq_mod_iff.mp (eq'.trans eq.symm)
  exact Nat.mod_eq_mod_iff.mpr ⟨k, l, by omega⟩

def recombine (s : Schedule) (n p q i u v : Nat) :=
  let z := mul s n p v (enc n p (R n))
  let h := mul s n p (rsaSub n p (enc n p u) z) i
  chain plus (n+n) v (mul s (n+n) (R (n+n)-1) h q) 0

theorem recombineExact {u v : Nat} (s : Schedule) (hn : 0 < n) (f : Field n p)
    (hq : q < R n) (hi : i < p) (inv : q*i%p = 1) (hu : u < p) (hv : v < q) :
    recombine s n p q i u v = (garner p q i u v, 0) := by
  dsimp only [recombine]
  rw [convert s f (Nat.lt_trans hv hq), encodedSub f, decode s f _ hi, Nat.mul_comm _ i]
  let h := i * ((u + p - v%p) % p) % p
  have ht : h < R n := Nat.lt_trans (Nat.mod_lt _ f.pos) f.fit
  rw [fullProduct s hn ht hq, Nat.mul_comm h q]
  have pv := (productBounds hn (Nat.lt_trans hv hq) hq).1
  have pq := (productBounds hn f.fit hq).2.2
  have sum := (crt f.pos inv hu hv).1
  change v + q*h < p*q at sum
  have bound : q*h < R (n+n) := by omega
  obtain ⟨eq, flag⟩ := plusChain pv bound (Nat.le_succ 0)
  have z : (chain plus (n+n) v (q*h) 0).2 = 0 := by
    apply Classical.byContradiction
    intro ne
    rw [show (chain plus (n+n) v (q*h) 0).2 = 1 by omega, Nat.mul_one] at eq
    omega
  rw [z, Nat.mul_zero] at eq
  exact Prod.ext (show (chain plus (n+n) v (q*h) 0).1 = v + q*h by omega) z

end Rsa
