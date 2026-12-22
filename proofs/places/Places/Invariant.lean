import Places.Model

/-! The invariant every transaction keeps. -/

namespace Places

def Entry.charges (a : Nat) (e : Entry) : Bool := e.phase ≠ .retired ∧ a ∈ e.chain

/-- `g`, at account `i`, holds no more than any issuer above it. -/
structure Lineage (grants : List Grant) (i : Nat) (g : Grant) : Prop where
  nodup : g.chain.Nodup
  self : i ∈ g.chain
  below : ∀ a ∈ g.chain, a ≤ i
  above : ∀ a ∈ g.chain, ∀ h, grants[a]? = some h →
    g.rights ⊆ h.rights ∧ g.limit ≤ h.limit ∧ (g.active → h.active) ∧ h.chain ⊆ g.chain

structure Sound (s : Store) : Prop where
  lineage : ∀ (i : Nat) (g : Grant), s.grants[i]? = some g → Lineage s.grants i g
  charged : ∀ (i : Nat) (e : Entry), s.entries[i]? = some e → e.chain.Nodup ∧ ∀ a ∈ e.chain, a < s.grants.length
  conserved : ∀ a, s.used a = s.entries.countP (Entry.charges a)
  within : ∀ (a : Nat) (g : Grant), s.grants[a]? = some g → s.used a ≤ g.limit
  binding : ∀ k i, s.bound k = some i ↔
    ∃ e, s.entries[i]? = some e ∧ e.phase ≠ .retired ∧ e.key = k
  receipted : ∀ (op : Nat) (r : Receipt), s.receipts op = some r → r.request.gen = s.gen ∧ r.request.op = op ∧
    ∀ b, r.outcome = .created b → ∃ e : Entry, s.entries[b]? = some e ∧
      e.key = r.request.key ∧ e.seed = r.request.seed ∧ e.room = r.request.room

theorem lt_of_get {l : List α} {i : Nat} {a : α} (h : l[i]? = some a) : i < l.length := by
  rcases Nat.lt_or_ge i l.length with hi | hi
  · exact hi
  · simp [List.getElem?_eq_none hi] at h

theorem fresh_inv (gen limit : Nat) (rights : List Nat) : Sound (.fresh gen limit rights) := by
  constructor
  · intro i g h
    have hi := lt_of_get h
    simp [Store.fresh] at hi
    subst hi
    simp [Store.fresh] at h
    subst h
    constructor <;> simp [Store.fresh]
  · intro i e h; simp [Store.fresh] at h
  · intro a; simp [Store.fresh]
  · intro a g _; simp [Store.fresh]
  · intro k i; simp [Store.fresh]
  · intro op r h; simp [Store.fresh] at h

theorem record_inv {s : Store} (h : Sound s) (r : Request) (o : Outcome) (hg : r.gen = s.gen)
    (ho : ∀ b, o = .created b → ∃ e : Entry, s.entries[b]? = some e ∧
      e.key = r.key ∧ e.seed = r.seed ∧ e.room = r.room) : Sound (s.record r o) := by
  refine ⟨h.lineage, h.charged, h.conserved, h.within, h.binding, ?_⟩
  intro op x hx
  simp only [Store.record, put] at hx
  split at hx
  · next heq =>
    cases hx
    exact ⟨hg, heq.symm, ho⟩
  · exact h.receipted op x hx

theorem create_inv {s : Store} (h : Sound s) (r : Request) (g : Grant) (hgen : r.gen = s.gen)
    (hg : s.grants[r.grant]? = some g) (hfree : s.bound r.key = none)
    (hroom : g.chain.all s.room = true) : Sound (s.create r g.chain) := by
  have hl := h.lineage _ _ hg
  have hsize := lt_of_get hg
  have old : ∀ {i : Nat} {e : Entry}, s.entries[i]? = some e → (s.create r g.chain).entries[i]? = some e := by
    intro i e he
    simp only [Store.create]
    rw [List.getElem?_append_left (lt_of_get he)]
    exact he
  have new : ∀ {i : Nat} {e : Entry}, (s.create r g.chain).entries[i]? = some e → s.entries[i]? = some e ∨
      (i = s.entries.length ∧ e.key = r.key ∧ e.chain = g.chain ∧ e.phase ≠ .retired) := by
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
      refine .inr ⟨by omega, rfl, rfl, ?_⟩
      dsimp only
      split <;> simp
  refine ⟨h.lineage, ?_, ?_, ?_, ?_, ?_⟩
  · intro i e he
    rcases new he with he | ⟨_, _, hc, _⟩
    · exact h.charged i e he
    · rw [hc]
      exact ⟨hl.nodup, fun a ha => Nat.lt_of_le_of_lt (hl.below a ha) hsize⟩
  · intro a
    have hp : (if r.fork then Phase.pending else Phase.live) ≠ .retired := by split <;> simp
    have hnew : Entry.charges a ⟨r.key, r.seed, r.room, r.op, g.chain,
        if r.fork then .pending else .live, false⟩ = decide (a ∈ g.chain) := by
      simp [Entry.charges, hp]
    simp only [Store.create, List.countP_append, List.countP_singleton]
    rw [hnew, ← h.conserved a]
    by_cases ha : a ∈ g.chain <;> simp [ha]
  · intro a x hx
    simp only [Store.create] at hx ⊢
    split
    · next ha =>
      have := List.all_eq_true.mp hroom a ha
      simp only [Store.room, hx, decide_eq_true_eq] at this
      omega
    · exact h.within a x hx
  · intro k i
    constructor
    · intro hb
      simp only [Store.create, put] at hb
      split at hb
      · next hk =>
        cases hb
        refine ⟨⟨r.key, r.seed, r.room, r.op, g.chain,
          if r.fork then .pending else .live, false⟩, by simp [Store.create], ?_, hk.symm⟩
        dsimp only
        split <;> simp
      · obtain ⟨e, he, rest⟩ := (h.binding k i).mp hb
        exact ⟨e, old he, rest⟩
    · rintro ⟨e, he, hp, hk⟩
      simp only [Store.create, put]
      rcases new he with he | ⟨hi, hkey, _, _⟩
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
      exact ⟨⟨r.key, r.seed, r.room, r.op, g.chain,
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
      · next g hg =>
        split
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
            · next hroom => exact create_inv h r g hgen hg hb hroom
            · exact record_inv h r _ hgen (by intro n hn; cases hn)
        · exact h
      · exact h

/-- Rewriting one birth's phase or erasure mark keeps what a receipt or lineage names. -/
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
      refine ⟨h.lineage, ?_, ?_, h.within, ?_, set_receipted h he ⟨rfl, rfl, rfl⟩⟩
      · intro i x hx
        rcases set_kept he i x hx with ⟨_, rfl⟩ | ⟨_, hx⟩
        · exact h.charged b e he
        · exact h.charged i x hx
      · intro a
        have := count_set s.entries b e { e with phase := .live } (Entry.charges a) he
        have hc := h.conserved a
        simp only [Entry.charges, hp] at this ⊢
        rw [hc]
        by_cases ha : a ∈ e.chain <;> simp [ha] at this ⊢ <;> omega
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
      refine ⟨h.lineage, ?_, ?_, ?_, ?_, set_receipted h he ⟨rfl, rfl, rfl⟩⟩
      · intro i x hx
        rcases set_kept he i x hx with ⟨_, rfl⟩ | ⟨_, hx⟩
        · exact h.charged b e he
        · exact h.charged i x hx
      · intro a
        have := count_set s.entries b e { e with phase := .retired } (Entry.charges a) he
        have hc := h.conserved a
        simp only [Entry.charges] at this ⊢ hc
        rw [hc]
        by_cases ha : a ∈ e.chain <;> simp [ha, hp] at this ⊢ <;> omega
      · intro a g hg
        have := h.within a g hg
        dsimp only
        split <;> omega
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
      refine ⟨h.lineage, ?_, ?_, h.within, ?_, set_receipted h he ⟨rfl, rfl, rfl⟩⟩
      · intro i x hx
        rcases set_kept he i x hx with ⟨_, rfl⟩ | ⟨_, hx⟩
        · exact h.charged b e he
        · exact h.charged i x hx
      · intro a
        have := count_set s.entries b e { e with erased := true } (Entry.charges a) he
        have hc := h.conserved a
        simp only [Entry.charges, hp] at this ⊢ hc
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

theorem delegate_inv {s : Store} (h : Sound s) (p l : Nat) (rs : List Nat) :
    Sound (s.delegate p l rs).1 := by
  unfold Store.delegate
  split
  · next g hg =>
    split
    · next ok =>
      obtain ⟨hact, hlim, hrights⟩ := ok
      have hl := h.lineage p g hg
      have hsize := lt_of_get hg
      have split_get : ∀ {i : Nat} {x : Grant},
          (s.grants ++ [⟨s.grants.length :: g.chain, l, rs, true⟩])[i]? = some x →
          s.grants[i]? = some x ∨
            (i = s.grants.length ∧ x = ⟨s.grants.length :: g.chain, l, rs, true⟩) := by
        intro i x hx
        rw [List.getElem?_append] at hx
        split at hx
        · exact .inl hx
        · have := lt_of_get hx
          simp at this
          have hz : i - s.grants.length = 0 := by omega
          rw [hz] at hx
          simp at hx
          exact .inr ⟨by omega, hx.symm⟩
      refine ⟨?_, ?_, h.conserved, ?_, h.binding, h.receipted⟩
      · intro i x hx
        rcases split_get hx with hx | ⟨rfl, rfl⟩
        · have hi := h.lineage i x hx
          have hlt := lt_of_get hx
          refine ⟨hi.nodup, hi.self, hi.below, fun a ha y hy => ?_⟩
          rcases split_get hy with hy | ⟨rfl, _⟩
          · exact hi.above a ha y hy
          · exact absurd (hi.below _ ha) (by omega)
        · refine ⟨?_, by simp, ?_, ?_⟩
          · refine List.nodup_cons.mpr ⟨fun hm => ?_, hl.nodup⟩
            exact absurd (hl.below _ hm) (by omega)
          · intro a ha
            rcases List.mem_cons.mp ha with rfl | ha
            · exact Nat.le_refl _
            · exact Nat.le_of_lt (Nat.lt_of_le_of_lt (hl.below a ha) hsize)
          · intro a ha y hy
            rcases split_get hy with hy | ⟨_, rfl⟩
            · rcases List.mem_cons.mp ha with rfl | ha
              · exact absurd (lt_of_get hy) (Nat.lt_irrefl _)
              · obtain ⟨h1, h2, h3, h4⟩ := hl.above a ha y hy
                exact ⟨fun _ hm => h1 (hrights hm), Nat.le_trans hlim h2, fun _ => h3 hact,
                  fun _ hm => List.mem_cons_of_mem _ (h4 hm)⟩
            · exact ⟨fun _ hm => hm, Nat.le_refl _, id, fun _ hm => hm⟩
      · intro i e he
        obtain ⟨hn, hb⟩ := h.charged i e he
        refine ⟨hn, fun a ha => ?_⟩
        have := hb a ha
        simp only [List.length_append, List.length_singleton]
        omega
      · intro a x hx
        rcases split_get hx with hx | ⟨rfl, _⟩
        · exact h.within a x hx
        · have hz : s.used s.grants.length = 0 := by
            rw [h.conserved, List.countP_eq_zero]
            intro e he
            obtain ⟨i, hi⟩ := List.mem_iff_getElem?.mp he
            simp only [Entry.charges, decide_eq_true_eq, not_and]
            intro _ hm
            exact absurd ((h.charged i e hi).2 _ hm) (Nat.lt_irrefl _)
          rw [hz]
          exact Nat.zero_le _
    · exact h
  · exact h

theorem withdraw_kept (g : Nat) (h : Grant) :
    (Store.withdraw g h).chain = h.chain ∧ (Store.withdraw g h).limit = h.limit ∧
      (Store.withdraw g h).rights = h.rights := by
  unfold Store.withdraw
  split <;> simp

theorem revoke_inv {s : Store} (h : Sound s) (g : Nat) : Sound (s.revoke g).1 := by
  have get : ∀ {i : Nat} {x : Grant}, (s.grants.map (Store.withdraw g))[i]? = some x →
      ∃ y, s.grants[i]? = some y ∧ x = Store.withdraw g y := by
    intro i x hx
    rw [List.getElem?_map] at hx
    cases hy : s.grants[i]? with
    | none => simp [hy] at hx
    | some y => exact ⟨y, rfl, by simpa [hy] using hx.symm⟩
  refine ⟨?_, ?_, h.conserved, ?_, h.binding, h.receipted⟩
  · intro i x hx
    obtain ⟨y, hy, rfl⟩ := get hx
    have hl := h.lineage i y hy
    obtain ⟨hc, hlim, hr⟩ := withdraw_kept g y
    refine ⟨by rw [hc]; exact hl.nodup, by rw [hc]; exact hl.self,
      by rw [hc]; exact hl.below, ?_⟩
    intro a ha z hz
    rw [hc] at ha
    obtain ⟨w, hw, rfl⟩ := get hz
    obtain ⟨hc', hlim', hr'⟩ := withdraw_kept g w
    obtain ⟨h1, h2, h3, h4⟩ := hl.above a ha w hw
    refine ⟨by rw [hr, hr']; exact h1, by rw [hlim, hlim']; exact h2, ?_,
      by rw [hc, hc']; exact h4⟩
    unfold Store.withdraw
    split
    · simp
    · next hy' =>
      rw [ite_eq_right (fun hm => hy' (h4 hm))]
      exact h3
  · intro i e he
    obtain ⟨hn, hb⟩ := h.charged i e he
    exact ⟨hn, fun a ha => by simpa [Store.revoke] using hb a ha⟩
  · intro a x hx
    obtain ⟨y, hy, rfl⟩ := get hx
    rw [(withdraw_kept g y).2.1]
    exact h.within a y hy

theorem apply_inv {s : Store} (h : Sound s) (e : Event) : Sound (s.apply e).1 := by
  cases e with
  | ensure r => exact ensure_inv h r
  | settle b => exact settle_inv h b
  | retire b => exact retire_inv h b
  | erase b => exact erase_inv h b
  | delegate p l r => exact delegate_inv h p l r
  | revoke g => exact revoke_inv h g

theorem run_inv {s : Store} (h : Sound s) (es : List Event) : Sound (s.run es) := by
  induction es generalizing s with
  | nil => exact h
  | cons e es ih => exact ih (apply_inv h e)

end Places
