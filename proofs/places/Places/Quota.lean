import Places.Grants

/-! Quota is debited once per birth and refunded once, when its retirement commits. -/

namespace Places

/-- Every counter is the number of unretired births, pending forks included, in its lineage. -/
theorem quota_is_conserved (gen limit : Nat) (rights : List Nat) (es : List Event) (a : Nat) :
    ((Store.fresh gen limit rights).run es).used a =
      ((Store.fresh gen limit rights).run es).entries.countP (Entry.charges a) :=
  (run_inv (fresh_inv gen limit rights) es).conserved a

/-- An ensure either adds one birth and debits its lineage by one, or changes neither. -/
theorem ensure_debits_its_birth (s : Store) (r : Request) :
    ((s.ensure r).1.entries = s.entries ∧ (s.ensure r).1.used = s.used) ∨
      ∃ g, s.grants[r.grant]? = some g ∧ s.bound r.key = none ∧
        (∀ a ∈ g.chain, s.room a = true) ∧ (s.ensure r).1 = s.create r g.chain := by
  unfold Store.ensure Store.admit
  split
  · exact .inl ⟨rfl, rfl⟩
  · split
    · exact .inl ⟨rfl, rfl⟩
    · split
      · next g hg =>
        split
        · split
          · repeat' split
            all_goals exact .inl ⟨rfl, rfl⟩
          · next hb =>
            split
            · next hr => exact .inr ⟨g, hg, hb, List.all_eq_true.mp hr, rfl⟩
            · exact .inl ⟨rfl, rfl⟩
        · exact .inl ⟨rfl, rfl⟩
      · exact .inl ⟨rfl, rfl⟩

/-- An ensure of a key that already stands, equivalent or conflicting, debits nothing. -/
theorem standing_key_debits_nothing (s : Store) (r : Request) {b : Nat}
    (hb : s.bound r.key = some b) : (s.ensure r).1.entries = s.entries ∧
      (s.ensure r).1.used = s.used ∧ (s.ensure r).1.bound = s.bound := by
  unfold Store.ensure Store.admit
  rw [hb]
  repeat' split
  all_goals first | exact ⟨rfl, rfl, rfl⟩ | simp_all

/-- Any number of ensures racing for one key, in any order, make at most one birth. -/
theorem racing_ensures_make_one_birth (s : Store) (k : Nat) (rs : List Request)
    (same : ∀ r ∈ rs, r.key = k) :
    (s.run (rs.map .ensure)).entries.length ≤ s.entries.length + 1 := by
  have settled : ∀ (rs : List Request) (t : Store) (b : Nat), t.bound k = some b →
      (∀ r ∈ rs, r.key = k) → (t.run (rs.map .ensure)).entries = t.entries := by
    intro rs
    induction rs with
    | nil => intros; rfl
    | cons r rs ih =>
      intro t b hb hk
      obtain ⟨h1, _, h3⟩ := standing_key_debits_nothing t r (b := b)
        (by rw [hk r (List.mem_cons_self ..)]; exact hb)
      simp only [List.map_cons, Store.run, Store.apply]
      rw [ih _ b (by rw [h3]; exact hb) (fun x hx => hk x (List.mem_cons_of_mem _ hx)), h1]
  induction rs generalizing s with
  | nil => simp [Store.run]
  | cons r rs ih =>
    have hr := same r (List.mem_cons_self ..)
    have ht := fun x hx => same x (List.mem_cons_of_mem r hx)
    simp only [List.map_cons, Store.run, Store.apply]
    rcases ensure_debits_its_birth s r with ⟨h1, _⟩ | ⟨g, _, _, _, h1⟩
    · have := ih (s.ensure r).1 ht
      rw [h1] at this
      exact this
    · rw [h1, settled rs (s.create r g.chain) s.entries.length
        (by simp [Store.create, put, hr]) ht]
      simp [Store.create]

/-- An authorized ensure that agrees with the standing birth joins it. -/
theorem equivalent_ensure_joins {s : Store} (r : Request) {b : Nat} {e : Entry} {g : Grant}
    (hgen : r.gen = s.gen) (new : s.receipts r.op = none) (hg : s.grants[r.grant]? = some g)
    (on : g.active = true) (may : createRight ∈ g.rights) (hb : s.bound r.key = some b)
    (he : s.entries[b]? = some e) (live : e.phase = .live) (hs : e.seed = r.seed)
    (hr : e.room = r.room) : (s.ensure r).2 = .created b := by
  simp [Store.ensure, Store.admit, hgen, new, hg, on, may, hb, he, hs, hr, live, Phase.reply]

/-- A different seed or room is a conflict that debits nothing. -/
theorem conflicting_ensure_is_refused {s : Store} (r : Request) {b : Nat} {e : Entry} {g : Grant}
    (hgen : r.gen = s.gen) (new : s.receipts r.op = none) (hg : s.grants[r.grant]? = some g)
    (on : g.active = true) (may : createRight ∈ g.rights) (hb : s.bound r.key = some b)
    (he : s.entries[b]? = some e) (differs : ¬(e.seed = r.seed ∧ e.room = r.room)) :
    (s.ensure r).2 = .conflict ∧ (s.ensure r).1.used = s.used ∧
      (s.ensure r).1.entries = s.entries := by
  simp [Store.ensure, Store.admit, hgen, new, hg, on, may, hb, he, differs, Store.record]

/-- Retiring a standing birth refunds one to each account of its lineage and none elsewhere. -/
theorem retirement_refunds_the_lineage {s : Store} (h : Sound s) {b : Nat} {e : Entry}
    (he : s.entries[b]? = some e) (up : e.phase ≠ .retired) (a : Nat) :
    (s.retire b).1.used a + (if a ∈ e.chain then 1 else 0) = s.used a := by
  have hpos : a ∈ e.chain → 0 < s.used a := by
    intro ha
    rw [h.conserved a, List.countP_pos_iff]
    exact ⟨e, List.mem_iff_getElem?.mpr ⟨b, he⟩, by simp [Entry.charges, up, ha]⟩
  simp only [Store.retire, he, up, ite_false]
  split
  · next ha => have := hpos ha; omega
  · rfl

theorem retired_retires_alone {s : Store} {b : Nat} {e : Entry} (he : s.entries[b]? = some e)
    (hp : e.phase = .retired) : (s.retire b).1 = s := by
  simp [Store.retire, he, hp]

/-- Retiring a retired birth again, however late, refunds nothing. -/
theorem retirement_refunds_once {s : Store} {b : Nat} {e : Entry} (he : s.entries[b]? = some e)
    (es : List Event) :
    let t := (s.retire b).1.run es
    (t.retire b).1 = t := by
  intro t
  have hr : ∃ x : Entry, (s.retire b).1.entries[b]? = some x ∧ x.phase = .retired := by
    simp only [Store.retire, he]
    split
    · next hp => exact ⟨e, he, hp⟩
    · exact ⟨_, List.getElem?_set_self (lt_of_get he), rfl⟩
  obtain ⟨x, hx, hp⟩ := hr
  obtain ⟨y, hy, _, _, _, _, _, hq, _⟩ := (run_keeps _ es).entry b x hx
  exact retired_retires_alone hy (hq hp)

/-- Only a committed retirement lowers a counter: a fork that is pending, an erasure and a
revocation do not. -/
theorem only_retirement_refunds (s : Store) (ev : Event) (a : Nat)
    (lower : (s.apply ev).1.used a < s.used a) : ∃ b, ev = .retire b := by
  cases ev with
  | retire b => exact ⟨b, rfl⟩
  | ensure r =>
    rcases ensure_debits_its_birth s r with ⟨_, h⟩ | ⟨g, _, _, _, h⟩
    · simp only [Store.apply, h] at lower
      exact absurd lower (Nat.lt_irrefl _)
    · simp only [Store.apply, h, Store.create] at lower
      split at lower <;> omega
  | settle b =>
    revert lower
    simp only [Store.apply, Store.settle]
    repeat' split
    all_goals simp
  | erase b =>
    revert lower
    simp only [Store.apply, Store.erase]
    repeat' split
    all_goals simp
  | delegate p l rs =>
    revert lower
    simp only [Store.apply, Store.delegate]
    repeat' split
    all_goals simp
  | revoke g => simp [Store.apply, Store.revoke] at lower

/-- A key is free for new intent only once the retirement of its birth has committed. -/
theorem key_is_held_until_retirement {s : Store} (h : Sound s) {b : Nat} {e : Entry}
    (he : s.entries[b]? = some e) (up : e.phase ≠ .retired) (r : Request) (hk : r.key = e.key) :
    (s.ensure r).1.entries = s.entries :=
  (standing_key_debits_nothing s r (b := b)
    (by rw [hk]; exact (h.binding _ _).mpr ⟨e, he, up, rfl⟩)).1

end Places
