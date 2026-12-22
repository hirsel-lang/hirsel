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

end Places
