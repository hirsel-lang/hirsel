import Places.Invariant

/-! A birth names one Place for ever: across retries, reuse of its key, and a restored Store. -/

namespace Places

/-- What every transaction leaves standing. -/
structure Keeps (s t : Store) : Prop where
  gen : t.gen = s.gen
  grows : s.entries.length ≤ t.entries.length
  entry : ∀ (i : Nat) (e : Entry), s.entries[i]? = some e → ∃ e' : Entry,
    t.entries[i]? = some e' ∧ e'.key = e.key ∧ e'.seed = e.seed ∧ e'.room = e.room ∧
      e'.op = e.op ∧ e'.chain = e.chain ∧ (e.phase = .retired → e'.phase = .retired) ∧
      (e.erased = true → e'.erased = true)
  receipt : ∀ (op : Nat) (r : Receipt), s.receipts op = some r → t.receipts op = some r
  grant : ∀ (i : Nat) (g : Grant), s.grants[i]? = some g → ∃ g' : Grant,
    t.grants[i]? = some g' ∧ g'.chain = g.chain ∧ g'.limit = g.limit ∧ g'.rights = g.rights ∧
      (g'.active = true → g.active = true)

theorem Keeps.refl (s : Store) : Keeps s s :=
  ⟨rfl, Nat.le_refl _, fun _ e h => ⟨e, h, rfl, rfl, rfl, rfl, rfl, id, id⟩, fun _ _ h => h,
    fun _ g h => ⟨g, h, rfl, rfl, rfl, id⟩⟩

theorem Keeps.trans {s t u : Store} (h : Keeps s t) (k : Keeps t u) : Keeps s u := by
  refine ⟨k.gen.trans h.gen, Nat.le_trans h.grows k.grows, ?_,
    fun op r hr => k.receipt op r (h.receipt op r hr), ?_⟩
  · intro i e he
    obtain ⟨e', he', a1, a2, a3, a4, a5, a6, a7⟩ := h.entry i e he
    obtain ⟨e'', he'', b1, b2, b3, b4, b5, b6, b7⟩ := k.entry i e' he'
    exact ⟨e'', he'', b1.trans a1, b2.trans a2, b3.trans a3, b4.trans a4, b5.trans a5,
      fun x => b6 (a6 x), fun x => b7 (a7 x)⟩
  · intro i g hg
    obtain ⟨g', hg', a1, a2, a3, a4⟩ := h.grant i g hg
    obtain ⟨g'', hg'', b1, b2, b3, b4⟩ := k.grant i g' hg'
    exact ⟨g'', hg'', b1.trans a1, b2.trans a2, b3.trans a3, fun x => a4 (b4 x)⟩

theorem record_keeps (s : Store) (r : Request) (o : Outcome) (hn : s.receipts r.op = none) :
    Keeps s (s.record r o) := by
  refine ⟨rfl, Nat.le_refl _, (Keeps.refl s).entry, ?_, (Keeps.refl s).grant⟩
  intro op x hx
  simp only [Store.record, put]
  split
  · next heq => rw [heq, hn] at hx; cases hx
  · exact hx

theorem set_keeps {s t : Store} {b : Nat} {e e' : Entry} (he : s.entries[b]? = some e)
    (ht : t.entries = s.entries.set b e') (hg : t.gen = s.gen) (hr : t.receipts = s.receipts)
    (hgr : t.grants = s.grants) (h1 : e'.key = e.key) (h2 : e'.seed = e.seed)
    (h3 : e'.room = e.room) (h4 : e'.op = e.op) (h5 : e'.chain = e.chain)
    (h6 : e.phase = .retired → e'.phase = .retired)
    (h7 : e.erased = true → e'.erased = true) : Keeps s t := by
  refine ⟨hg, by rw [ht]; simp, ?_, by rw [hr]; exact fun _ _ h => h,
    by rw [hgr]; exact (Keeps.refl s).grant⟩
  intro i x hx
  refine ⟨_, by rw [ht]; exact set_get he i x hx, ?_⟩
  by_cases hi : i = b
  · subst hi
    rw [he] at hx
    cases hx
    simp only [ite_true]
    exact ⟨h1, h2, h3, h4, h5, h6, h7⟩
  · simp [hi]

theorem ensure_keeps (s : Store) (r : Request) : Keeps s (s.ensure r).1 := by
  unfold Store.ensure
  split
  · exact .refl s
  · split
    · exact .refl s
    · next hn =>
      split
      · split
        · unfold Store.admit
          split
          · split
            · split
              · exact record_keeps s r _ hn
              · exact record_keeps s r _ hn
            · exact .refl s
          · split
            · refine ⟨rfl, by simp [Store.create], ?_, ?_, (Keeps.refl s).grant⟩
              · intro i e he
                refine ⟨e, ?_, rfl, rfl, rfl, rfl, rfl, id, id⟩
                simp only [Store.create]
                rw [List.getElem?_append_left (lt_of_get he)]
                exact he
              · intro op x hx
                simp only [Store.create, put]
                split
                · next heq => rw [heq, hn] at hx; cases hx
                · exact hx
            · exact record_keeps s r _ hn
        · exact .refl s
      · exact .refl s

theorem apply_keeps (s : Store) (e : Event) : Keeps s (s.apply e).1 := by
  cases e with
  | ensure r => exact ensure_keeps s r
  | settle b =>
    simp only [Store.apply, Store.settle]
    split
    · next e he =>
      split
      · next hp => exact set_keeps he rfl rfl rfl rfl rfl rfl rfl rfl rfl (by simp [hp]) id
      · exact .refl s
    · exact .refl s
  | retire b =>
    simp only [Store.apply, Store.retire]
    split
    · next e he =>
      split
      · exact .refl s
      · exact set_keeps he rfl rfl rfl rfl rfl rfl rfl rfl rfl (fun _ => rfl) id
    · exact .refl s
  | erase b =>
    simp only [Store.apply, Store.erase]
    split
    · next e he =>
      split
      · exact set_keeps he rfl rfl rfl rfl rfl rfl rfl rfl rfl id (fun _ => rfl)
      · exact .refl s
    · exact .refl s
  | delegate p l rs =>
    simp only [Store.apply, Store.delegate]
    split
    · split
      · refine ⟨rfl, Nat.le_refl _, (Keeps.refl s).entry, fun _ _ h => h, ?_⟩
        intro i g hg
        refine ⟨g, ?_, rfl, rfl, rfl, id⟩
        dsimp only
        rw [List.getElem?_append_left (lt_of_get hg)]
        exact hg
      · exact .refl s
    · exact .refl s
  | revoke g =>
    refine ⟨rfl, Nat.le_refl _, (Keeps.refl s).entry, fun _ _ h => h, ?_⟩
    intro i x hx
    obtain ⟨h1, h2, h3⟩ := withdraw_kept g x
    refine ⟨Store.withdraw g x, by simp [Store.apply, Store.revoke, hx], h1, h2, h3, ?_⟩
    unfold Store.withdraw
    split <;> simp

theorem run_keeps (s : Store) (es : List Event) : Keeps s (s.run es) := by
  induction es generalizing s with
  | nil => exact .refl s
  | cons e es ih => exact (apply_keeps s e).trans (ih _)

/-- At most one birth holds a key. -/
theorem one_birth_per_key {s : Store} (h : Sound s) {i j : Nat} {x y : Entry}
    (hx : s.entries[i]? = some x) (hy : s.entries[j]? = some y) (px : x.phase ≠ .retired)
    (py : y.phase ≠ .retired) (same : x.key = y.key) : i = j := by
  have hi := (h.binding x.key i).mpr ⟨x, hx, px, rfl⟩
  have hj := (h.binding x.key j).mpr ⟨y, hy, py, same.symm⟩
  rw [hi] at hj
  exact Option.some.inj hj

/-- A retired birth is never live again, whatever runs next. -/
theorem retired_for_ever {s : Store} {b : Nat} {e : Entry} (he : s.entries[b]? = some e)
    (hr : e.phase = .retired) (es : List Event) : (s.run es).current b = .gone := by
  obtain ⟨e', he', _, _, _, _, _, hp, _⟩ := (run_keeps s es).entry b e he
  simp [Store.current, he', hp hr, Phase.reply]

/-- A retry whose birth was retired returns `gone` and changes nothing, however late it comes
and whatever has since taken its key. -/
theorem late_retry_is_gone {s : Store} {r : Request} {b : Nat} {e : Entry}
    (hs : s.receipts r.op = some ⟨r, .created b⟩) (he : s.entries[b]? = some e)
    (hr : e.phase = .retired) (es : List Event) :
    (s.run es).ensure r = (s.run es, .gone) := by
  have k := run_keeps s es
  have hrec := k.receipt _ _ hs
  have hg := retired_for_ever he hr es
  unfold Store.ensure
  split
  · rfl
  · simp [hrec, Store.replay, hg]

/-- A retry of a request whose birth still stands returns that birth and changes nothing. -/
theorem retry_returns_the_birth {s : Store} {r : Request} {b : Nat} {e : Entry}
    (hs : s.receipts r.op = some ⟨r, .created b⟩) (hg : r.gen = s.gen)
    (he : s.entries[b]? = some e) (hl : e.phase = .live) : s.ensure r = (s, .created b) := by
  simp [Store.ensure, hg, hs, Store.replay, Store.current, he, hl, Phase.reply]

/-- One operation identity never carries two requests. -/
theorem operation_is_one_request {s : Store} {r : Request} {seen : Receipt}
    (hs : s.receipts r.op = some seen) (hg : r.gen = s.gen) (hd : seen.request ≠ r) :
    s.ensure r = (s, .misused) := by
  simp [Store.ensure, hg, hs, Store.replay, hd]

/-- Reusing a key makes a birth no earlier state ever held. -/
theorem reuse_is_a_fresh_birth {s : Store} (r : Request) {b : Nat} {e : Entry}
    (he : (s.ensure r).1.entries[b]? = some e) (hn : (s.ensure r).1.entries ≠ s.entries)
    (hb : s.entries[b]? = none) (earlier : Nat) (x : Entry)
    (hx : s.entries[earlier]? = some x) : b ≠ earlier ∧ b = s.entries.length := by
  have hlen : (s.ensure r).1.entries.length ≤ s.entries.length + 1 := by
    revert hn
    unfold Store.ensure Store.admit
    repeat' split
    all_goals simp [Store.record, Store.create]
  have := lt_of_get he
  have := lt_of_get hx
  have hge : s.entries.length ≤ b := by
    rcases Nat.lt_or_ge b s.entries.length with hlt | hge
    · rw [List.getElem?_eq_getElem hlt] at hb; cases hb
    · exact hge
  omega

/-! ## Restoring a copied Store

`register` is the generation source outside the Store. A restore draws the next generation from
it, so nothing in the copy can say which births, operations or grants still stand. -/

structure World where
  register : Nat
  store : Store

inductive Act
  | commit (e : Event)
  | restore (copy : Store) (limit : Nat) (rights : List Nat)

namespace World

def step (w : World) : Act → World
  | .commit e => { w with store := (w.store.apply e).1 }
  | .restore _ l rs => ⟨w.register + 1, .fresh (w.register + 1) l rs⟩

def run (w : World) : List Act → World
  | [] => w
  | a :: as => (w.step a).run as

structure Ok (w : World) : Prop where
  sound : Sound w.store
  current : w.store.gen = w.register

end World

theorem world_step {w : World} (h : w.Ok) (a : Act) : (w.step a).Ok := by
  cases a with
  | commit e => exact ⟨apply_inv h.sound e, (apply_keeps _ e).gen.trans h.current⟩
  | restore _ l rs => exact ⟨fresh_inv _ l rs, rfl⟩

theorem world_run {w : World} (h : w.Ok) (as : List Act) : (w.run as).Ok := by
  induction as generalizing w with
  | nil => exact h
  | cons a as ih => exact ih (world_step h a)

theorem register_grows (w : World) (as : List Act) : w.register ≤ (w.run as).register := by
  induction as generalizing w with
  | nil => exact Nat.le_refl _
  | cons a as ih =>
    refine Nat.le_trans ?_ (ih _)
    cases a <;> simp [World.step]

/-- After any restore, whatever the copy holds, a request made before it is `gone`. -/
theorem restored_store_refuses_old_requests {w : World} (h : w.Ok) (copy : Store) (l : Nat)
    (rs : List Nat) (as : List Act) (r : Request) (old : r.gen ≤ w.register) :
    let after := (w.step (.restore copy l rs)).run as
    after.store.ensure r = (after.store, .gone) := by
  intro after
  have hok : after.Ok := world_run (world_step h _) as
  have hreg : w.register + 1 ≤ after.register := register_grows (w.step (.restore copy l rs)) as
  have : r.gen ≠ after.store.gen := by rw [hok.current]; omega
  simp [Store.ensure, this]

/-- A retired birth held in a copy: mounting the copy as it stands brings the birth back, so the
new generation above is needed. -/
theorem mounted_copy_would_resurrect : ∃ (s : Store) (b : Nat),
    (s.run [.retire b]).current b = .gone ∧ s.current b = .created b :=
  ⟨(Store.fresh 1 1 [createRight]).run [.ensure ⟨1, 0, 0, 0, 0, 0, false⟩], 0, by decide,
    by decide⟩

end Places
