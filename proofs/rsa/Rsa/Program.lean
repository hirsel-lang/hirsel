import Rsa.Calls

namespace Rsa

variable {n m a b x e : Nat}

/-- A table index and the number of squarings after that multiplication.
    Public runs use index one. Private runs use the high-to-low nibbles. -/
abbrev Program := List (Nat × Nat)

def exponent : Program → Nat → Nat
  | [], acc => acc
  | (d,k)::tail, acc => exponent tail ((acc+d)*2^k)

def entry (s : Schedule) (n m base : Nat) : Nat → Nat
  | 0 => mul s n m (one n) (enc n m (R n))
  | d+1 => mul s n m (entry s n m base d) base

def execute (s : Schedule) (n m base : Nat) : Program → Nat → Nat
  | [], acc => acc
  | (d,k)::tail, acc =>
    let z := mul s n m acc (entry s n m base d)
    execute s n m base tail (squares s n m k z)

theorem table (s : Schedule) (f : Field n m) (base d : Nat) :
    entry s n m (enc n m base) d = enc n m (base^d) := by
  induction d with
  | zero => rw [entry, (oneExact f).1, convert s f (Nat.lt_trans f.large f.fit), Nat.pow_zero]
  | succ d ih => rw [entry, ih, encoded s f, Nat.pow_succ]

theorem executeExact (s : Schedule) (f : Field n m) (base : Nat) (prog : Program) (acc : Nat) :
    execute s n m (enc n m base) prog (enc n m (base^acc)) =
      enc n m (base ^ exponent prog acc) := by
  induction prog generalizing acc with
  | nil => rfl
  | cons pair tail ih =>
    obtain ⟨d,k⟩ := pair
    rw [execute, table s f, encoded s f, squared s f, ← Nat.pow_add, ← Nat.pow_mul, ih, exponent]

def power (s : Schedule) (n m base : Nat) (prog : Program) :=
  execute s n m base prog (entry s n m base 0)

theorem powerExact (s : Schedule) (f : Field n m) (base : Nat) (prog : Program) :
    power s n m (enc n m base) prog = enc n m (base ^ exponent prog 0) := by
  rw [power, table s f, executeExact s f]

def runHalf (s : Schedule) (n m a b : Nat) (pub priv : Program) :=
  let t := power s n m b pub
  let acc := mul s n m (mul s n m b t) a
  let tail := mul s n m a t
  mul s n m (power s n m acc priv) tail

theorem halfExact (s : Schedule) (f : Field n m) (a b : Nat) (he : 1 < e)
    {pub priv : Program} (ep : exponent pub 0 = e-1) (xp : exponent priv 0 = x-1) :
    runHalf s n m (enc n m a) (enc n m b) pub priv = enc n m (half m e x a b) := by
  dsimp only [runHalf]
  rw [powerExact s f, ep, encoded s f, encoded s f, encoded s f,
    powerExact s f, xp, encoded s f, ← Nat.pow_succ', show (e-1).succ = e by omega,
    Nat.mul_comm (b^e) a, ← Nat.mul_assoc, half, enc, enc, Nat.mod_mul_mod]

def publicOp (s : Schedule) (n m value : Nat) (pub : Program) :=
  mul s n m (power s n m (mul s n m value (enc n m (R n))) pub) value

theorem publicExact (s : Schedule) (f : Field n m) (ha : a < m) (he : 1 < e)
    {pub : Program} (ep : exponent pub 0 = e-1) : publicOp s n m a pub = a^e%m := by
  rw [publicOp, convert s f (Nat.lt_trans ha f.fit), powerExact s f, ep, decode s f _ ha,
      ← Nat.pow_succ, show (e-1).succ = e by omega]

theorem oddExponent (h : Exp m e x) (hm : m%2 = 1) : x%2 = 1 := by
  have t := Nat.mod_add_div (e*x) (m-1)
  rw [show e*x%(m-1) = 1 from h] at t
  have prod : e*x%2 = 1 := by
    rw [← t, Nat.add_mod, Nat.mul_mod, show (m-1)%2 = 0 by omega, Nat.zero_mul]
  rw [Nat.mul_mod] at prod
  by_cases z : x%2 = 0
  · simp [z] at prod
  · omega

theorem trim (x : Nat) (odd : x%2 = 1) : x/2*2 = x-1 := by omega

/-- 64*n = odd * 2^k at exit from rsa_constant's halving loop. -/
theorem splitBits {bits : Nat} (h : 0 < bits) :
    ∃ odd k : Nat, odd%2 = 1 ∧ odd*2^k = bits := by
  by_cases z : bits%2 = 1
  · exact ⟨bits, 0, z, by simp⟩
  · obtain ⟨odd, k, ho, hk⟩ := splitBits (bits := bits/2) (by omega)
    exact ⟨odd, k+1, ho, by rw [Nat.pow_succ, ← Nat.mul_assoc, hk]; omega⟩
termination_by bits
decreasing_by omega

structure Layout (bits n odd k : Nat) : Prop where
  bytes : halfBytes bits = 8*n
  quads : n%4 = 0 ∧ n > 0
  half : 64*n = odd*2^k
  full : 64*(n+n) = odd*2^(k+1)
  tail : odd%2 = 1 ∧ 0 < k ∧ k+1 < 256

theorem layout2048 : Layout 2048 16 1 10 := by constructor <;> decide
theorem layout3072 : Layout 3072 24 3 9 := by constructor <;> decide
theorem layout4096 : Layout 4096 32 1 11 := by constructor <;> decide

theorem supported {bits : Nat} (range : 2048 ≤ bits ∧ bits ≤ 4096) :
    ∃ n odd k, Layout bits n odd k := by
  rcases (show bits = 2048 ∨ (2049 ≤ bits ∧ bits ≤ 2560) ∨ (2561 ≤ bits ∧ bits ≤ 3072) ∨
    (3073 ≤ bits ∧ bits ≤ 3584) ∨ (3585 ≤ bits ∧ bits ≤ 4096) by omega) with
    eq | h | h | h | h
  · subst bits; exact ⟨_, _, _, layout2048⟩
  · refine ⟨20, 5, 8, ?_⟩
    constructor
    · unfold halfBytes; omega
    all_goals decide
  · refine ⟨24, 3, 9, ?_⟩
    constructor
    · unfold halfBytes; omega
    all_goals decide
  · refine ⟨28, 7, 8, ?_⟩
    constructor
    · unfold halfBytes; omega
    all_goals decide
  · refine ⟨32, 1, 11, ?_⟩
    constructor
    · unfold halfBytes; omega
    all_goals decide

theorem parameters {bits p q odd k : Nat} (w : Width bits p q)
    (lp : p%2 = 1) (lq : q%2 = 1) (sz : Layout bits n odd k) (s : Schedule) :
    Field n p ∧ Field n q ∧ Field (n+n) (p*q) ∧
    constant s n p ((bits+1)/2-2) odd k = enc n p (R n) ∧
    constant s n q ((bits+1)/2-2) odd k = enc n q (R n) ∧
    constant s (n+n) (p*q) (bits-1) odd (k+1) = enc (n+n) (p*q) (R (n+n)) := by
  have ln : p*q%2 = 1 := by rw [Nat.mul_mod, lp, lq]
  obtain ⟨start, fit, startN, fitN⟩ := widths w ln
  obtain ⟨startQ, fitQ, _, _⟩ := widths w.swap (by rw [Nat.mul_comm]; exact ln)
  have size := sz.bytes
  have big := Nat.pow_pos (n := (bits+1)/2-2) (by decide : 0 < 2)
  have bigN := Nat.pow_pos (n := bits-1) (by decide : 0 < 2)
  have fp : Field n p := ⟨lp, by omega, by rw [radixBits, show 64*n = 8*halfBytes bits by omega]; exact fit⟩
  have fq : Field n q := ⟨lq, by omega, by rw [radixBits, show 64*n = 8*halfBytes bits by omega]; exact fitQ⟩
  have fn : Field (n+n) (p*q) :=
    ⟨ln, by omega, by rw [radixBits, show 64*(n+n) = 16*halfBytes bits by omega]; exact fitN⟩
  exact ⟨fp, fq, fn, constantExact s fp start sz.half.symm, constantExact s fq startQ sz.half.symm,
    constantExact s fn startN sz.full.symm⟩

end Rsa
