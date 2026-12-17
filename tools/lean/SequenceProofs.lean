import Generated.Sequence

namespace SequenceProofs

structure Line where
  row : Nat
  origin : Nat
  counter : Nat

structure Rewrite where
  target : Line
  initial : Nat
  schemas : Nat

def permitted (source : Line) (r : Rewrite) : Prop :=
  0 < source.origin ∧ source.origin ≤ source.row ∧ source.row < r.initial ∧
  0 < source.counter ∧ source.counter < r.initial ∧
  source.counter ≠ source.row ∧ source.counter ≠ source.origin ∧
  r.initial ≤ r.target.row ∧ r.target.row < 2^32 - 1 ∧
  r.target.origin = source.origin ∧ r.target.counter = source.counter ∧ r.schemas = 1

instance (source : Line) (r : Rewrite) : Decidable (permitted source r) := by
  unfold permitted
  infer_instance

def publish (source : Line) : List Rewrite → Option Line
  | [] => some source
  | r :: rs => if permitted source r then publish r.target rs else none

theorem publish_one (source : Line) (r : Rewrite) :
    publish source [r] = some r.target ↔ permitted source r := by
  simp [publish]

theorem successor_iff (source origin counter target first retained initial : UInt32) (schemas : Nat) :
    store.transfer.sequence_successor source origin counter target first retained initial
      (decide (schemas = 1)) = true ↔
    publish ⟨source.toNat, origin.toNat, counter.toNat⟩
      [⟨⟨target.toNat, first.toNat, retained.toNat⟩, initial.toNat, schemas⟩] =
      some ⟨target.toNat, first.toNat, retained.toNat⟩ := by
  rw [publish_one]
  simp [store.transfer.sequence_successor, permitted, UInt32.lt_iff_toNat_lt,
    UInt32.le_iff_toNat_le, ← UInt32.toNat_inj]
  omega

theorem custody (source result : Line) (r : Rewrite) (rs : List Rewrite)
    (accepted : publish source (r :: rs) = some result) :
    result.counter = source.counter ∧ result.origin = source.origin ∧
    source.row < result.row ∧ 0 < result.counter ∧ result.counter ≠ result.origin ∧
    result.counter ≠ result.row := by
  induction rs generalizing source r with
  | nil =>
    simp [publish] at accepted
    obtain ⟨valid, rfl⟩ := accepted
    unfold permitted at valid
    omega
  | cons next rest ih =>
    rw [publish] at accepted
    split at accepted
    · rename_i valid
      have step := ih r.target next accepted
      unfold permitted at valid
      omega
    · contradiction

theorem refused (source current : Line) (prior : List Rewrite) (r : Rewrite) (rest : List Rewrite)
    (reached : publish source prior = some current) (invalid : ¬ permitted current r) :
    publish source (prior ++ r :: rest) = none := by
  induction prior generalizing source with
  | nil =>
    simp [publish] at reached
    subst source
    simp [publish, invalid]
  | cons head tail ih =>
    rw [publish] at reached
    split at reached
    · rename_i valid
      simpa [publish, valid] using ih head.target reached
    · contradiction

end SequenceProofs
