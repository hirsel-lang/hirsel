import Places.Model

/-! The invariant every transaction keeps. -/

namespace Places

def Entry.charged (e : Entry) : Bool := e.phase ≠ .retired

structure Sound (s : Store) : Prop where
  conserved : s.used = s.entries.countP Entry.charged
  binding : ∀ k i, s.bound k = some i ↔
    ∃ e, s.entries[i]? = some e ∧ e.phase ≠ .retired ∧ e.key = k
  receipted : ∀ (op : Nat) (r : Receipt), s.receipts op = some r → r.request.gen = s.gen ∧ r.request.op = op ∧
    ∀ b, r.outcome = .created b → ∃ e : Entry, s.entries[b]? = some e ∧
      e.key = r.request.key ∧ e.seed = r.request.seed ∧ e.room = r.request.room

theorem lt_of_get {l : List α} {i : Nat} {a : α} (h : l[i]? = some a) : i < l.length := by
  rcases Nat.lt_or_ge i l.length with hi | hi
  · exact hi
  · simp [List.getElem?_eq_none hi] at h

theorem fresh_inv (gen : Nat) (a : Approval) : Sound (.fresh gen a) := by
  constructor
  · simp [Store.fresh]
  · intro k i; simp [Store.fresh]
  · intro op r h; simp [Store.fresh] at h

theorem record_inv {s : Store} (h : Sound s) (r : Request) (o : Outcome) (hg : r.gen = s.gen)
    (ho : ∀ b, o = .created b → ∃ e : Entry, s.entries[b]? = some e ∧
      e.key = r.key ∧ e.seed = r.seed ∧ e.room = r.room) : Sound (s.record r o) := by
  refine ⟨h.conserved, h.binding, ?_⟩
  intro op x hx
  simp only [Store.record, put] at hx
  split at hx
  · next heq =>
    cases hx
    exact ⟨hg, heq.symm, ho⟩
  · exact h.receipted op x hx

theorem create_inv {s : Store} (h : Sound s) (r : Request) (hgen : r.gen = s.gen)
    (hfree : s.bound r.key = none) : Sound (s.create r) := by
  have old : ∀ {i : Nat} {e : Entry}, s.entries[i]? = some e → (s.create r).entries[i]? = some e := by
    intro i e he
    simp only [Store.create]
    rw [List.getElem?_append_left (lt_of_get he)]
    exact he
  have new : ∀ {i : Nat} {e : Entry}, (s.create r).entries[i]? = some e → s.entries[i]? = some e ∨
      (i = s.entries.length ∧ e.key = r.key ∧ e.phase ≠ .retired) := by
    intro i e he
    simp only [Store.create, List.getElem?_append] at he
    split at he
    · exact .inl he
    · next hi =>
      have := lt_of_get he
      simp at this
      have hz : i - s.entries.length = 0 := by omega
      rw [hz] at he
      simp at he
      subst he
      refine .inr ⟨by omega, rfl, ?_⟩
      dsimp only
      split <;> simp
  refine ⟨?_, ?_, ?_⟩
  · have hp : (if r.fork then Phase.pending else .live) ≠ .retired := by split <;> simp
    simp [Store.create, List.countP_append, Entry.charged, hp, h.conserved]
  · intro k i
    constructor
    · intro hb
      simp only [Store.create, put] at hb
      split at hb
      · next hk =>
        cases hb
        refine ⟨⟨r.key, r.seed, r.room, r.op,
          if r.fork then .pending else .live, false⟩, by simp [Store.create], ?_, hk.symm⟩
        dsimp only
        split <;> simp
      · obtain ⟨e, he, rest⟩ := (h.binding k i).mp hb
        exact ⟨e, old he, rest⟩
    · rintro ⟨e, he, hp, hk⟩
      simp only [Store.create, put]
      rcases new he with he | ⟨hi, hkey, _⟩
      · have hb := (h.binding k i).mpr ⟨e, he, hp, hk⟩
        split
        · next heq => rw [heq, hfree] at hb; cases hb
        · exact hb
      · rw [ite_eq_left (hk.symm.trans hkey), hi]
  · intro op x hx
    simp only [Store.create, put] at hx
    split at hx
    · next heq =>
      cases hx
      refine ⟨hgen, heq.symm, ?_⟩
      intro b hb
      cases hb
      exact ⟨⟨r.key, r.seed, r.room, r.op,
        if r.fork then .pending else .live, false⟩, by simp [Store.create], rfl, rfl, rfl⟩
    · obtain ⟨a, b, c⟩ := h.receipted op x hx
      refine ⟨a, b, fun n hn => ?_⟩
      obtain ⟨e, he, rest⟩ := c n hn
      exact ⟨e, old he, rest⟩

theorem ensure_inv {s : Store} (h : Sound s) (r : Request) : Sound (s.ensure r).1 := by
  unfold Store.ensure
  split
  · exact h
  · next hgen =>
    have hgen : r.gen = s.gen := Decidable.not_not.mp hgen
    split
    · exact h
    · split
      · exact h
      · unfold Store.admit
        split
        · next b hb =>
          split
          · next e he =>
            obtain ⟨e', he', _, hk⟩ := (h.binding _ _).mp hb
            rw [he] at he'
            cases he'
            split
            · next hsame =>
              refine record_inv h r _ hgen ?_
              intro n hn
              cases hn
              exact ⟨e, he, hk, hsame.1, hsame.2⟩
            · exact record_inv h r _ hgen (by intro n hn; cases hn)
          · exact h
        · next hb =>
          split
          · exact create_inv h r hgen hb
          · exact record_inv h r _ hgen (by intro n hn; cases hn)

/-- Rewriting one birth's phase or erasure mark keeps what a receipt names. -/
theorem set_kept {s : Store} {b : Nat} {e e' : Entry} (he : s.entries[b]? = some e)
    (i : Nat) (x : Entry) (hx : (s.entries.set b e')[i]? = some x) :
    (i = b ∧ x = e') ∨ (i ≠ b ∧ s.entries[i]? = some x) := by
  have hb := lt_of_get he
  by_cases hi : i = b
  · subst hi
    rw [List.getElem?_set_self hb] at hx
    exact .inl ⟨rfl, (Option.some.inj hx).symm⟩
  · rw [List.getElem?_set_ne (fun h => hi h.symm)] at hx
    exact .inr ⟨hi, hx⟩

theorem set_get {s : Store} {b : Nat} {e e' : Entry} (he : s.entries[b]? = some e)
    (i : Nat) (x : Entry) (hx : s.entries[i]? = some x) :
    (s.entries.set b e')[i]? = some (if i = b then e' else x) := by
  have hb := lt_of_get he
  by_cases hi : i = b
  · subst hi
    simp [List.getElem?_set_self hb]
  · rw [List.getElem?_set_ne (fun h => hi h.symm), hx, ite_eq_right hi]

theorem set_receipted {s : Store} (h : Sound s) {b : Nat} {e e' : Entry}
    (he : s.entries[b]? = some e)
    (same : e'.key = e.key ∧ e'.seed = e.seed ∧ e'.room = e.room) :
    ∀ op r, s.receipts op = some r → r.request.gen = s.gen ∧ r.request.op = op ∧
      ∀ n, r.outcome = .created n → ∃ x, (s.entries.set b e')[n]? = some x ∧
        x.key = r.request.key ∧ x.seed = r.request.seed ∧ x.room = r.request.room := by
  intro op r hr
  obtain ⟨hg, ho, hc⟩ := h.receipted op r hr
  refine ⟨hg, ho, fun n hn => ?_⟩
  obtain ⟨x, hx, hk, hs, hm⟩ := hc n hn
  refine ⟨_, set_get he n x hx, ?_⟩
  by_cases hi : n = b
  · subst hi
    rw [he] at hx
    cases hx
    simp [same, hk, hs, hm]
  · simp [hi, hk, hs, hm]

theorem count_set (l : List Entry) (b : Nat) (e e' : Entry) (p : Entry → Bool)
    (he : l[b]? = some e) :
    (l.set b e').countP p + (if p e then 1 else 0) = l.countP p + (if p e' then 1 else 0) := by
  induction l generalizing b with
  | nil => simp at he
  | cons x xs ih =>
    cases b with
    | zero =>
      simp at he
      subst he
      simp only [List.set_cons_zero, List.countP_cons]
      omega
    | succ n =>
      simp at he
      have := ih n he
      simp only [List.set_cons_succ, List.countP_cons]
      omega

theorem settle_inv {s : Store} (h : Sound s) (b : Nat) : Sound (s.settle b).1 := by
  unfold Store.settle
  split
  · next e he =>
    split
    · next hp =>
      refine ⟨?_, ?_, set_receipted h he ⟨rfl, rfl, rfl⟩⟩
      · have := count_set s.entries b e { e with phase := .live } (Entry.charged) he
        have hc := h.conserved
        simp only [Entry.charged, hp] at this ⊢
        rw [hc]
        simp at this ⊢
        omega
      · intro k i
        rw [h.binding k i]
        constructor
        · rintro ⟨x, hx, hr, hk⟩
          refine ⟨_, set_get he i x hx, ?_⟩
          by_cases hi : i = b
          · subst hi
            rw [he] at hx
            cases hx
            simp [hk]
          · simp [hi, hr, hk]
        · rintro ⟨x, hx, hr, hk⟩
          rcases set_kept he i x hx with ⟨rfl, rfl⟩ | ⟨_, hx⟩
          · exact ⟨e, he, by simp [hp], hk⟩
          · exact ⟨x, hx, hr, hk⟩
    · exact h
  · exact h

theorem retire_inv {s : Store} (h : Sound s) (b : Nat) : Sound (s.retire b).1 := by
  unfold Store.retire
  split
  · next e he =>
    split
    · exact h
    · next hp =>
      refine ⟨?_, ?_, set_receipted h he ⟨rfl, rfl, rfl⟩⟩
      · have := count_set s.entries b e { e with phase := .retired } (Entry.charged) he
        have hc := h.conserved
        simp only [Entry.charged] at this ⊢ hc
        rw [hc]
        simp [hp] at this ⊢
        omega
      · intro k i
        simp only [put]
        constructor
        · intro hb
          split at hb
          · cases hb
          · next hk =>
            obtain ⟨x, hx, hr, hkey⟩ := (h.binding k i).mp hb
            have hi : i ≠ b := by
              intro hi
              subst hi
              rw [he] at hx
              cases hx
              exact hk hkey.symm
            exact ⟨x, by rw [set_get he i x hx, ite_eq_right hi], hr, hkey⟩
        · rintro ⟨x, hx, hr, hkey⟩
          rcases set_kept he i x hx with ⟨_, rfl⟩ | ⟨hi, hx⟩
          · exact absurd rfl hr
          · have hb := (h.binding k i).mpr ⟨x, hx, hr, hkey⟩
            split
            · next hk =>
              have := (h.binding k b).mpr ⟨e, he, hp, hk.symm⟩
              rw [hb] at this
              exact absurd (Option.some.inj this) hi
            · exact hb
  · exact h

theorem erase_inv {s : Store} (h : Sound s) (b : Nat) : Sound (s.erase b).1 := by
  unfold Store.erase
  split
  · next e he =>
    split
    · next hp =>
      refine ⟨?_, ?_, set_receipted h he ⟨rfl, rfl, rfl⟩⟩
      · have := count_set s.entries b e { e with erased := true } (Entry.charged) he
        have hc := h.conserved
        simp only [Entry.charged, hp] at this ⊢ hc
        rw [hc]
        simpa using this.symm
      · intro k i
        rw [h.binding k i]
        constructor
        · rintro ⟨x, hx, hr, hk⟩
          have hi : i ≠ b := by
            intro hi
            subst hi
            rw [he] at hx
            cases hx
            exact hr hp
          exact ⟨x, by rw [set_get he i x hx, ite_eq_right hi], hr, hk⟩
        · rintro ⟨x, hx, hr, hk⟩
          rcases set_kept he i x hx with ⟨_, rfl⟩ | ⟨_, hx⟩
          · exact absurd hp hr
          · exact ⟨x, hx, hr, hk⟩
    · exact h
  · exact h

theorem replace_inv {s : Store} (h : Sound s) (a : Approval) : Sound (s.replace a).1 := by
  unfold Store.replace
  split
  · exact ⟨h.conserved, h.binding, h.receipted⟩
  · exact h

theorem apply_inv {s : Store} (h : Sound s) (e : Event) : Sound (s.apply e).1 := by
  cases e with
  | ensure r => exact ensure_inv h r
  | settle b => exact settle_inv h b
  | retire b => exact retire_inv h b
  | erase b => exact erase_inv h b
  | replace a => exact replace_inv h a

theorem run_inv {s : Store} (h : Sound s) (es : List Event) : Sound (s.run es) := by
  induction es generalizing s with
  | nil => exact h
  | cons e es ih => exact ih (apply_inv h e)

end Places
