import Places.Identity

/-! The installed App replaces the approval. Authority is looked up by name on every request. -/

namespace Places

theorem installation_owns_namespace (s : Store) (es : List Event) :
    (s.run es).approval.owner = s.approval.owner :=
  (run_keeps s es).owner

theorem other_app_refused (s : Store) (a : Approval) (other : a.owner ≠ s.approval.owner) :
    s.replace a = (s, .denied) := by
  simp [Store.replace, other]

theorem replacement_keeps_charges (s : Store) (a : Approval) (same : a.owner = s.approval.owner) :
    let t := (s.replace a).1
    t.approval = a ∧ t.gen = s.gen ∧ t.used = s.used ∧ t.entries = s.entries ∧
      t.bound = s.bound ∧ t.receipts = s.receipts := by
  simp [Store.replace, same]

/-- Every intervening commit except an approval leaves the current rights intact. -/
def latest (a : Approval) : List Event → Approval
  | [] => a
  | .replace b :: es => latest (if b.owner = a.owner then b else a) es
  | _ :: es => latest a es

theorem current_approval (s : Store) (es : List Event) : (s.run es).approval = latest s.approval es := by
  induction es generalizing s with
  | nil => rfl
  | cons ev es ih =>
    rw [Store.run, ih]
    cases ev with
    | replace a =>
      simp only [Store.apply, Store.replace, latest]
      split <;> rfl
    | ensure r =>
      simp only [Store.apply, Store.ensure, Store.admit, latest]
      repeat' split
      all_goals rfl
    | settle b =>
      simp only [Store.apply, Store.settle, latest]
      repeat' split
      all_goals rfl
    | retire b =>
      simp only [Store.apply, Store.retire, latest]
      repeat' split
      all_goals rfl
    | erase b =>
      simp only [Store.apply, Store.erase, latest]
      repeat' split
      all_goals rfl

theorem denied_before_lookup (s : Store) (r : Request) (gen : r.gen = s.gen)
    (missing : s.approval.allows r.holder ensureBit = false) : s.ensure r = (s, .denied) := by
  simp [Store.ensure, gen, missing]

/-- Even a receipt recorded by the former holder cannot authorize a retry. -/
theorem dropped_holder_is_denied (s : Store) (es : List Event) (r : Request) (gen : r.gen = s.gen)
    (missing : (latest s.approval es).allows r.holder ensureBit = false) :
    (s.run es).ensure r = (s.run es, .denied) :=
  denied_before_lookup _ _ (gen.trans (run_keeps s es).gen.symm) (by rwa [current_approval])

/-- No other name, including that of the member that started a Place, can supply a bit. -/
theorem only_named_rights (a : Approval) (name : String) (bit : Nat) :
    a.allows name bit = true ↔ ∃ mask, (name, mask) ∈ a.holders ∧ mask.testBit bit = true := by
  simp [Approval.allows, List.any_eq_true]
  constructor
  · rintro ⟨_, mask, h, rfl, bit⟩
    exact ⟨mask, h, bit⟩
  · rintro ⟨mask, h, bit⟩
    exact ⟨name, mask, h, rfl, bit⟩

theorem replacement_replays_for_new_holder (s : Store) (r : Request) (out : Outcome)
    (old : s.receipts r.op = some ⟨r.toIntent, out⟩) (gen : r.gen = s.gen)
    (a : Approval) (same : a.owner = s.approval.owner) (name : String)
    (may : a.allows name ensureBit = true) :
    let t := (s.replace a).1
    t.ensure { r with holder := name } = (t, s.replay r ⟨r.toIntent, out⟩) := by
  simp [Store.replace, same, Store.ensure, gen, may, old, Store.replay, Store.current]

end Places
