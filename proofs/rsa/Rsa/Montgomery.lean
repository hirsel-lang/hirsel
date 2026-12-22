import Rsa.Field

namespace Rsa

variable {m n a b t v : Nat}

theorem topCarry {hi carry bit : Nat} (h : hi < B) (c : carry < B) (f : bit ≤ 1) :
    (hi+carry+bit)/B ≤ 1 := by unfold B at *; omega

theorem armStep (ht : t < a+m) (b v : Nat) :
    dropLow m v (t + a*(b%B)) < a+m := by
  let d := digit v (t + a*(b%B))
  have pos : 0 < B := by decide
  have hd : d < B := Nat.mod_lt _ pos
  have hx := Nat.mul_le_mul_left m hd
  have hy := Nat.mul_le_mul_left a (Nat.mod_lt b pos)
  rw [Nat.mul_succ] at hx hy
  rw [dropLow, Nat.div_lt_iff_lt_mul pos, Nat.add_mul]
  change t + a*(b%B) + m*d < _
  omega

theorem x86Step (ht : t < m*(R (n+1)+1)) (v : Nat) :
    dropLow m v t < m*(R n+1) := by
  have pos : 0 < B := by decide
  have hd : digit v t < B := Nat.mod_lt _ pos
  have h := Nat.mul_le_mul_left m hd
  rw [Nat.mul_succ] at h ht
  rw [R, Nat.pow_succ] at ht
  rw [dropLow, Nat.div_lt_iff_lt_mul pos, Nat.mul_assoc, Nat.succ_mul, Nat.mul_add]
  unfold R at *
  omega

/-- At each step the remaining x86 scratch has n words above the field and one bit.
    The Arm accumulator has the field width and one bit. -/
theorem scratch {len : Nat} (hm : m < R len) (ha : a < R len) :
    (t < m*(R n+1) → t / (R len * R n) ≤ 1) ∧
    (t < a+m → t / R len ≤ 1) := by
  have pos (k : Nat) : 0 < R k := Nat.pow_pos (by decide)
  constructor
  · intro ht
    have := Nat.mul_le_mul_right (R n + 1) (Nat.le_of_lt hm)
    simp only [Nat.mul_succ] at this ht
    have := Nat.mul_le_mul_left (R len) (pos n)
    rw [Nat.mul_one] at this
    exact Nat.le_of_lt_succ ((Nat.div_lt_iff_lt_mul (Nat.mul_pos (pos len) (pos n))).mpr
      (by omega))
  · intro ht
    exact Nat.le_of_lt_succ ((Nat.div_lt_iff_lt_mul (pos len)).mpr (by omega))

structure Field (n m : Nat) : Prop where
  odd : m%2 = 1
  large : 1 < m
  fit : m < R n

theorem Field.pos (f : Field n m) : 0 < m := Nat.lt_trans (by decide) f.large

inductive Schedule where
  | x86
  | arm

def raw (s : Schedule) (n m a b : Nat) :=
  match s with
  | .x86 => rows m (liftWord m 5) 0 n 0 (product a n b)
  | .arm => rows m (liftWord m 5) a n b 0

def mul (s : Schedule) (n m a b : Nat) :=
  let u := raw s n m a b
  finish n m (u % R n) (u / R n)

variable {s : Schedule}

theorem rawExact (s : Schedule) (f : Field n m) (a : Nat) (hb : b < R n) :
    ∃ k, k < R n ∧ R n * raw s n m a b = a*b + m*k := by
  have inv := inverseWord f.odd
  cases s with
  | arm => simpa [raw] using rowsExact inv a 0 hb
  | x86 =>
    have pos : 0 < R n := Nat.pow_pos (by decide)
    simpa [raw, productExact a hb] using rowsExact inv 0 (a*b) pos

theorem oneSubtraction {k : Nat} (eq : R n * t = a*b + m*k) :
    t < 2*m ↔ a*b + m*k < R n * (2*m) := by
  rw [← eq, Nat.mul_lt_mul_left (show 0 < R n from Nat.pow_pos (by decide))]

theorem reduced (s : Schedule) (f : Field n m) (hb : b < R n) (limit : a*b < m*R n) :
    mul s n m a b < m ∧ R n * mul s n m a b % m = a*b%m := by
  obtain ⟨k, hk, eq⟩ := rawExact s f a hb
  have small : raw s n m a b < 2*m := by
    apply (oneSubtraction eq).mpr
    have := Nat.mul_lt_mul_of_pos_left hk f.pos
    rw [Nat.mul_comm (R n), Nat.mul_assoc]
    omega
  have pos : 0 < R n := Nat.pow_pos (by decide)
  unfold mul
  rw [finishReduced f.fit (Nat.mod_lt _ pos) (by rw [Nat.mod_add_div]; exact small),
      Nat.mod_add_div]
  exact ⟨Nat.mod_lt _ f.pos, by rw [Nat.mul_mod_mod, eq, Nat.add_mul_mod_self_left]⟩

theorem callerBound (f : Field n m) (ha : a < R n) (hb : b < m) : a*b < m*R n := by
  rw [Nat.mul_comm]
  exact Nat.mul_lt_mul_of_le_of_lt (Nat.le_of_lt hb) ha f.pos

theorem mulSpec (s : Schedule) (f : Field n m) (ha : a < R n) (hb : b < m) :
    mul s n m a b < m ∧ R n * mul s n m a b % m = a*b%m :=
  reduced s f (Nat.lt_trans hb f.fit) (callerBound f ha hb)

theorem mulValue {z : Nat} (s : Schedule) (f : Field n m) (ha : a < R n) (hb : b < m)
    (h : a*b%m = R n*z%m) : mul s n m a b = z%m := by
  obtain ⟨u, inv⟩ := radixUnit f.odd f.large n
  obtain ⟨lt, eq⟩ := mulSpec s f ha hb
  exact (Nat.mod_eq_of_lt lt).symm.trans (cancel inv (eq.trans h))

def enc (n m a : Nat) := a * R n % m

theorem encSmall (f : Field n m) (a : Nat) : enc n m a < m := Nat.mod_lt _ f.pos

theorem encoded (s : Schedule) (f : Field n m) (a b : Nat) :
    mul s n m (enc n m a) (enc n m b) = enc n m (a*b) := by
  apply mulValue s f (Nat.lt_trans (encSmall f _) f.fit) (encSmall f _)
  unfold enc
  rw [Nat.mod_mul_mod, Nat.mul_mod_mod]
  congr 1
  grind

theorem decode (s : Schedule) (f : Field n m) (a : Nat) {b : Nat} (hb : b < m) :
    mul s n m (enc n m a) b = a*b%m := by
  apply mulValue s f (Nat.lt_trans (encSmall f _) f.fit) hb
  rw [enc, Nat.mod_mul_mod]
  congr 1
  grind

theorem convert (s : Schedule) (f : Field n m) (ha : a < R n) :
    mul s n m a (enc n m (R n)) = enc n m a := by
  apply mulValue s f ha (encSmall f _)
  rw [enc, Nat.mul_mod_mod]
  congr 1
  grind

def rsaReduce (s : Schedule) (n m hi lo square : Nat) :=
  rsaAdd n m (mul s n m (mul s n m hi square) square) (mul s n m lo square)

theorem reduceWide (s : Schedule) (f : Field n m) (hi : a < R n) (lo : b < R n) :
    rsaReduce s n m a b (enc n m (R n)) = enc n m (a*R n+b) := by
  rw [rsaReduce, convert s f hi, encoded s f, convert s f lo,
    addReduced f.fit (encSmall f _) (encSmall f _)]
  unfold enc
  rw [Nat.mod_add_mod, Nat.add_mod_mod, Nat.add_mul]

def one (n : Nat) := 1 % R n

theorem oneExact (f : Field n m) : one n = 1 ∧ one n < m := by
  rw [one, Nat.mod_eq_of_lt (Nat.lt_trans f.large f.fit)]
  exact ⟨rfl, f.large⟩

def doubles (n m : Nat) : Nat → Nat → Nat
  | 0, x => x
  | k+1, x => doubles n m k (rsaAdd n m x x)

theorem doubled (f : Field n m) (k : Nat) (ha : a < m) :
    doubles n m k a = a * 2^k % m := by
  induction k generalizing a with
  | zero => simp [doubles, Nat.mod_eq_of_lt ha]
  | succ k ih =>
    rw [doubles, addReduced f.fit ha ha, ih (Nat.mod_lt _ f.pos), Nat.mod_mul_mod,
      Nat.pow_succ', ← Nat.mul_assoc, Nat.mul_two]

def squares (s : Schedule) (n m : Nat) : Nat → Nat → Nat
  | 0, x => x
  | k+1, x => squares s n m k (mul s n m x x)

theorem squared (s : Schedule) (f : Field n m) (k x : Nat) :
    squares s n m k (enc n m x) = enc n m (x^(2^k)) := by
  induction k generalizing x with
  | zero => simp [squares]
  | succ k ih =>
    rw [squares, encoded s f, ih, Nat.pow_succ', Nat.pow_mul, Nat.pow_two]

def constant (s : Schedule) (n m below odd k : Nat) :=
  squares s n m k (doubles n m (64*n+odd-below) (2^below))

theorem constantExact (s : Schedule) (f : Field n m) {below odd k : Nat}
    (start : 2^below < m) (factor : odd * 2^k = 64*n) :
    constant s n m below odd k = R n * R n % m := by
  have rad : R n = 2^(64*n) := (Nat.pow_mul 2 64 n).symm
  have bound : below ≤ 64*n := by
    have h := Nat.lt_trans start f.fit
    rw [rad] at h
    exact Nat.le_of_not_gt (fun e => Nat.not_lt_of_ge
      (Nat.pow_le_pow_right (by decide) (Nat.le_of_lt e)) h)
  have init : doubles n m (64*n+odd-below) (2^below) = enc n m (2^odd) := by
    rw [doubled f _ start, ← Nat.pow_add, show below+(64*n+odd-below) = odd+64*n by omega,
      Nat.pow_add, enc, rad]
  rw [constant, init, squared s f, ← Nat.pow_mul, factor, ← rad, enc]

end Rsa
