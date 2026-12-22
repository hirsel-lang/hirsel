import Std

namespace Rsa

variable {m a b c d : Nat}

theorem mulEq (h : a%m = b%m) (g : c%m = d%m) :
    a*c%m = b*d%m := by rw [Nat.mul_mod, h, g, ← Nat.mul_mod]

theorem mulLeft (x : Nat) (h : a%m = b%m) :
    x*a%m = x*b%m := mulEq rfl h

theorem mulRight (x : Nat) (h : a%m = b%m) :
    a*x%m = b*x%m := mulEq h rfl

theorem powEq (n : Nat) (h : a%m = b%m) :
    a^n%m = b^n%m := by rw [Nat.pow_mod, h, ← Nat.pow_mod]

theorem undo (inv : a*b%m = 1) (x : Nat) : a*(b*x)%m = x%m := by
  rw [← Nat.mul_assoc, Nat.mul_mod, inv, Nat.one_mul, Nat.mod_mod]

theorem cancel (inv : a*b%m = 1) (h : a*c%m = a*d%m) : c%m = d%m := by
  rw [Nat.mul_comm] at inv
  rw [← undo inv c, ← undo inv d, mulLeft b h]

theorem modNonzero (inv : a*b%m = 1) (x : Nat) (hx : x%m ≠ 0) : a*x%m ≠ 0 := by
  intro z
  exact hx (cancel inv (d := 0) (by simpa using z) |>.trans (Nat.zero_mod _))

/-- Primality expressed by invertibility of each nonzero residue. -/
structure Prime (p : Nat) : Prop where
  oddSize : 2 < p
  unit : ∀ a, a % p ≠ 0 → ∃ b, a*b%p = 1

private theorem productPerm {xs ys : List Nat} (h : xs.Perm ys) : xs.prod = ys.prod := by
  induction h with
  | nil => rfl
  | cons _ _ ih => simp [ih]
  | swap => simp only [List.prod_cons]; grind
  | trans _ _ i j => exact i.trans j

private theorem productMap (a p : Nat) (xs : List Nat) :
    (xs.map (fun x => a*x%p)).prod % p = a^xs.length * xs.prod % p := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    simp only [List.map_cons, List.prod_cons, List.length_cons, Nat.pow_succ, Nat.mod_mul_mod]
    rw [mulLeft _ ih, show a*x*(a^xs.length * xs.prod) = a^xs.length * a * (x * xs.prod) by grind]

private theorem productUnit {p : Nat} (hp : Prime p) (xs : List Nat)
    (h : ∀ x ∈ xs, x%p ≠ 0) : ∃ b, xs.prod*b%p = 1 := by
  induction xs with
  | nil => exact ⟨1, by simp [Nat.mod_eq_of_lt (show 1 < p from Nat.lt_trans (by decide) hp.oddSize)]⟩
  | cons x xs ih =>
    obtain ⟨u, hu⟩ := hp.unit x (h x (by simp))
    obtain ⟨v, hv⟩ := ih (fun y hy => h y (by simp [hy]))
    refine ⟨u*v, ?_⟩
    rw [List.prod_cons, show x * xs.prod * (u*v) = x*(u*(xs.prod*v)) by grind,
      undo hu, hv]

theorem fermat {p : Nat} (hp : Prime p) (ha : a%p ≠ 0) : a^(p-1)%p = 1 := by
  have pos := hp.oddSize
  obtain ⟨b, inv⟩ := hp.unit a ha
  have rev : b*a%p = 1 := by rw [Nat.mul_comm, inv]
  let xs := List.range' 1 (p-1)
  have mem (x : Nat) : x ∈ xs ↔ x < p ∧ x%p ≠ 0 := by
    simp only [xs, List.mem_range', Nat.one_mul]
    constructor
    · rintro ⟨i, hi, rfl⟩
      rw [Nat.mod_eq_of_lt (by omega : 1+i < p)]
      omega
    · rintro ⟨hx, h⟩
      rw [Nat.mod_eq_of_lt hx] at h
      exact ⟨x-1, by omega, by omega⟩
  have nd : xs.Nodup := List.nodup_range'
  have nd' : (xs.map (fun x => a*x%p)).Nodup := by
    apply List.pairwise_map.mpr
    apply List.Pairwise.imp_of_mem _ nd
    intro x y hx hy ne eq
    have := cancel inv eq
    rw [Nat.mod_eq_of_lt ((mem x).mp hx).1, Nat.mod_eq_of_lt ((mem y).mp hy).1] at this
    exact ne this
  have perm := (List.perm_ext_iff_of_nodup nd' nd).2 (by
    intro x
    rw [List.mem_map]
    constructor
    · rintro ⟨y, hy, rfl⟩
      rw [mem, Nat.mod_mod]
      exact ⟨Nat.mod_lt _ (by omega), modNonzero inv y ((mem y).mp hy).2⟩
    · intro hx
      obtain ⟨lt, nz⟩ := (mem x).mp hx
      refine ⟨b*x%p, ?_, ?_⟩
      · rw [mem, Nat.mod_mod]
        exact ⟨Nat.mod_lt _ (by omega), modNonzero rev x nz⟩
      · rw [Nat.mul_mod_mod, undo inv, Nat.mod_eq_of_lt lt])
  obtain ⟨z, hz⟩ := productUnit hp xs (fun x hx => ((mem x).mp hx).2)
  have h := productMap a p xs
  rw [productPerm perm, show xs.length = p-1 by simp [xs], Nat.mul_comm] at h
  exact (cancel hz (d := 1) (by rw [Nat.mul_one, h])).trans (Nat.mod_eq_of_lt (by omega))

end Rsa
