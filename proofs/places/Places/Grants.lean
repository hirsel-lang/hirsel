import Places.Identity

/-! Delegation only restricts, and revoking a grant reaches its descendants and nothing else. -/

namespace Places

/-- `d` descends from `a`: `a` is `d` itself or an issuer above it. -/
def Under (s : Store) (a d : Nat) : Prop := ∃ g, s.grants[d]? = some g ∧ a ∈ g.chain

/-- A delegated grant holds no right and no limit its issuers lack. -/
theorem delegation_restricts {s : Store} (h : Sound s) {a d : Nat} {g i : Grant}
    (hd : s.grants[d]? = some g) (ha : s.grants[a]? = some i) (under : a ∈ g.chain) :
    g.rights ⊆ i.rights ∧ g.limit ≤ i.limit :=
  let ⟨h1, h2, _, _⟩ := (h.lineage d g hd).above a under i ha
  ⟨h1, h2⟩

/-- Everything standing under a grant, through however many delegations, fits its limit. -/
theorem descendants_share_one_budget {s : Store} (h : Sound s) {a : Nat} {g : Grant}
    (ha : s.grants[a]? = some g) : s.entries.countP (Entry.charges a) ≤ g.limit := by
  rw [← h.conserved a]
  exact h.within a g ha

/-- Revoking a grant withdraws every descendant, for ever. -/
theorem revocation_reaches_descendants {s : Store} {a d : Nat} (under : Under s a d)
    (es : List Event) : ∀ g, ((s.revoke a).1.run es).grants[d]? = some g → g.active = false := by
  obtain ⟨x, hx, ha⟩ := under
  intro g hg
  have hw : (s.revoke a).1.grants[d]? = some { x with active := false } := by
    simp [Store.revoke, hx, Store.withdraw, ha]
  obtain ⟨g', hg', _, _, _, hact⟩ := (run_keeps _ es).grant d _ hw
  rw [hg] at hg'
  cases hg'
  cases hv : g.active with
  | false => rfl
  | true => exact absurd (hact hv) (by simp)

/-- Revoking a grant leaves every grant outside it exactly as it was. -/
theorem revocation_spares_the_rest {s : Store} {a d : Nat} {g : Grant}
    (hd : s.grants[d]? = some g) (outside : a ∉ g.chain) :
    (s.revoke a).1.grants[d]? = some g := by
  simp [Store.revoke, hd, Store.withdraw, outside]

/-- Two grants delegated from one issuer: revoking one spares the other. -/
theorem revocation_spares_a_sibling {s : Store} (h : Sound s) {p i j : Nat} {gp gi gj : Grant}
    (hp : s.grants[p]? = some gp) (hi : s.grants[i]? = some gi) (hj : s.grants[j]? = some gj)
    (ci : gi.chain = i :: gp.chain) (cj : gj.chain = j :: gp.chain) (ne : i ≠ j) :
    (s.revoke i).1.grants[j]? = some gj := by
  refine revocation_spares_the_rest hj ?_
  rw [cj]
  intro hm
  rcases List.mem_cons.mp hm with he | hm
  · exact ne he
  · have := (h.lineage i gi hi).nodup
    rw [ci] at this
    have _ := hp
    exact (List.nodup_cons.mp this).1 hm

/-- A withdrawn grant creates nothing and spends nothing. -/
theorem withdrawn_grant_creates_nothing {s : Store} (r : Request) {g : Grant}
    (hg : s.grants[r.grant]? = some g) (off : g.active = false) : (s.ensure r).1 = s := by
  simp only [Store.ensure, hg, off]
  repeat' split
  all_goals first | rfl | simp_all

/-- Revoking an issuer changes no counter, no birth and no recorded lineage. -/
theorem revocation_keeps_charges (s : Store) (a : Nat) :
    (s.revoke a).1.used = s.used ∧ (s.revoke a).1.entries = s.entries := ⟨rfl, rfl⟩

/-- A birth outlives its issuer, and retiring it still refunds the lineage it was charged to. -/
theorem birth_outlives_its_issuer {s : Store} (h : Sound s) (a : Nat) (es : List Event)
    {b : Nat} {e : Entry} (he : s.entries[b]? = some e) :
    ∃ e' : Entry, ((s.revoke a).1.run es).entries[b]? = some e' ∧ e'.chain = e.chain ∧
      ∀ c, ((s.revoke a).1.run es).used c =
        ((s.revoke a).1.run es).entries.countP (Entry.charges c) := by
  obtain ⟨e', h1, _, _, _, _, h2, _⟩ := (run_keeps (s.revoke a).1 es).entry b e he
  exact ⟨e', h1, h2, (run_inv (revoke_inv h a) es).conserved⟩

/-! ## Transitive Delegation Closure & Authority Non-Escalation -/

/-- Every existing grant stands under itself. -/
theorem under_refl {s : Store} (h : Sound s) {a : Nat} {g : Grant}
    (ha : s.grants[a]? = some g) : Under s a a :=
  ⟨g, ha, (h.lineage a g ha).self⟩

/-- The delegation relation `Under` is transitive across arbitrary delegation depth. -/
theorem under_trans {s : Store} (h : Sound s) {a b c : Nat}
    (hab : Under s a b) (hbc : Under s b c) : Under s a c := by
  obtain ⟨gb, hgb, ha_in_b⟩ := hab
  obtain ⟨gc, hgc, hb_in_c⟩ := hbc
  have hsub := ((h.lineage c gc hgc).above b hb_in_c gb hgb).2.2.2
  exact ⟨gc, hgc, hsub ha_in_b⟩

/-- Across any two-hop (and by induction arbitrary) delegation chain `a → b → c`, rights, limits,
and liveness degrade monotonically. -/
theorem delegation_chain_monotone {s : Store} (h : Sound s) {a b c : Nat}
    {ga gb gc : Grant} (ha : s.grants[a]? = some ga) (hb : s.grants[b]? = some gb)
    (hc : s.grants[c]? = some gc) (hab : a ∈ gb.chain) (hbc : b ∈ gc.chain) :
    gc.rights ⊆ gb.rights ∧ gb.rights ⊆ ga.rights ∧
    gc.limit ≤ gb.limit ∧ gb.limit ≤ ga.limit ∧
    (gc.active → gb.active) ∧ (gb.active → ga.active) ∧
    a ∈ gc.chain := by
  obtain ⟨r1, l1, a1, _⟩ := (h.lineage b gb hb).above a hab ga ha
  obtain ⟨r2, l2, a2, c2⟩ := (h.lineage c gc hc).above b hbc gb hb
  exact ⟨r2, r1, l2, l1, a2, a1, c2 hab⟩

/-- From a fresh namespace, every grant created across any sequence of events lies inside the
root tenant's (`0`) delegation closure and never exceeds the root's rights or quota limit. -/
theorem delegation_closure_monotone (gen limit : Nat) (rights : List Nat) (es : List Event)
    {d : Nat} {g : Grant}
    (hd : ((Store.fresh gen limit rights).run es).grants[d]? = some g) :
    Under ((Store.fresh gen limit rights).run es) 0 d ∧
    g.rights ⊆ rights ∧ g.limit ≤ limit := by
  have hroot_all : ∀ (s : Store) (xs : List Event),
      (∀ (i : Nat) (x : Grant), s.grants[i]? = some x → 0 ∈ x.chain) →
      ∀ (i : Nat) (x : Grant), (s.run xs).grants[i]? = some x → 0 ∈ x.chain := by
    intro s xs
    induction xs generalizing s with
    | nil => intro h0 i x hx; exact h0 i x hx
    | cons e xs ih =>
      intro h0 i x hx
      refine ih (s.apply e).1 ?_ i x hx
      intro j y hy
      cases e with
      | ensure r =>
        simp only [Store.apply, Store.ensure] at hy
        split at hy
        · exact h0 j y hy
        · split at hy
          · exact h0 j y hy
          · split at hy
            · split at hy
              · unfold Store.admit at hy
                split at hy
                · split at hy
                  · split at hy <;> exact h0 j y hy
                  · exact h0 j y hy
                · split at hy <;> exact h0 j y hy
              · exact h0 j y hy
            · exact h0 j y hy
      | settle b =>
        simp only [Store.apply, Store.settle] at hy
        split at hy
        · split at hy <;> exact h0 j y hy
        · exact h0 j y hy
      | retire b =>
        simp only [Store.apply, Store.retire] at hy
        split at hy
        · split at hy <;> exact h0 j y hy
        · exact h0 j y hy
      | erase b =>
        simp only [Store.apply, Store.erase] at hy
        split at hy
        · split at hy <;> exact h0 j y hy
        · exact h0 j y hy
      | delegate p l rs =>
        simp only [Store.apply, Store.delegate] at hy
        split at hy
        · next gp hgp =>
          split at hy
          · dsimp only at hy
            rw [List.getElem?_append] at hy
            split at hy
            · exact h0 j y hy
            · have hlt := lt_of_get hy
              simp only [List.length_singleton] at hlt
              have hz : j - s.grants.length = 0 := by omega
              rw [hz] at hy
              simp only [List.getElem?_cons_zero, Option.some.injEq] at hy
              subst hy
              exact List.mem_cons_of_mem _ (h0 p gp hgp)
          · exact h0 j y hy
        · exact h0 j y hy
      | revoke a =>
        simp only [Store.apply, Store.revoke, List.getElem?_map] at hy
        cases hgy : s.grants[j]? with
        | none => simp [hgy] at hy
        | some gy =>
          simp only [hgy, Option.map_some, Option.some.injEq] at hy
          subst hy
          rw [(withdraw_kept a gy).1]
          exact h0 j gy hgy
  have h0_fresh : ∀ (i : Nat) (x : Grant), (Store.fresh gen limit rights).grants[i]? = some x → 0 ∈ x.chain := by
    intro i x hx
    have hlt := lt_of_get hx
    simp only [Store.fresh, List.length_singleton] at hlt
    have hi : i = 0 := by omega
    subst hi
    simp only [Store.fresh, List.getElem?_cons_zero, Option.some.injEq] at hx
    subst hx
    simp
  have h0_in : 0 ∈ g.chain := hroot_all _ es h0_fresh d g hd
  have hsound : Sound ((Store.fresh gen limit rights).run es) :=
    run_inv (fresh_inv gen limit rights) es
  have hroot_present :
      ∃ g0, ((Store.fresh gen limit rights).run es).grants[0]? = some g0 ∧
        g0.rights = rights ∧ g0.limit = limit := by
    obtain ⟨g0, hg0, _, hlim, hrig, _⟩ :=
      (run_keeps (Store.fresh gen limit rights) es).grant 0 ⟨[0], limit, rights, true⟩
        (by simp [Store.fresh])
    exact ⟨g0, hg0, hrig, hlim⟩
  obtain ⟨g0, hg0, hrig0, hlim0⟩ := hroot_present
  obtain ⟨hrig, hlim⟩ := delegation_restricts hsound hd hg0 h0_in
  exact ⟨⟨g, hd, h0_in⟩, hrig0 ▸ hrig, hlim0 ▸ hlim⟩

/-- A right absent from the root tenant can never be gained by any delegated grant after any
history of events. -/
theorem absent_right_never_regained (gen limit : Nat) (rights : List Nat) (r : Nat)
    (habs : r ∉ rights) (es : List Event) {d : Nat} {g : Grant}
    (hd : ((Store.fresh gen limit rights).run es).grants[d]? = some g) :
    r ∉ g.rights := fun hr =>
  habs ((delegation_closure_monotone gen limit rights es hd).2.1 hr)

/-- Once a grant (or any ancestor above it) is revoked, it can never delegate a child grant
again across any future event sequence. -/
theorem revoked_grant_cannot_delegate {s : Store} {a p : Nat} (under : Under s a p)
    (es : List Event) (limit : Nat) (rights : List Nat) :
    ((s.revoke a).1.run es).delegate p limit rights = ((s.revoke a).1.run es, .denied) := by
  unfold Store.delegate
  cases hp : ((s.revoke a).1.run es).grants[p]? with
  | none => rfl
  | some gp =>
    have hoff := revocation_reaches_descendants under es gp hp
    simp [hoff]

end Places
