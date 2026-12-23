import Places.Recipe

namespace Places.Recipe.Input

variable {r : Input} {e : Export} {s : Site} {o : Object}

/-- A use has a witness from one export, even when another export reached it first. -/
def Reaches (r : Input) (e : Export) (s : Site) (o : Object) : Prop :=
  e ∈ r.exports ∧
  ((s, o) ∈ grants e ∨ ∃ h g, root e = some h ∧ Path r.groupsAt r.edge h g ∧
    (s, o) ∈ r.groupUses g)

theorem binding_iff_reaches : (e, s, o) ∈ r.bindings ↔ r.Reaches e s o := by
  have sites : (e, s, o) ∈ r.bindings ↔ e ∈ r.exports ∧ (s, o) ∈ r.uses e := by
    simp [bindings]
  rw [sites]
  simp [uses, Reaches, walk_exact, exists_and_left]

theorem required_iff_reached : o ∈ r.required ↔ ∃ e s, r.Reaches e s o := by
  simp only [required, List.mem_eraseDups, List.mem_map, Prod.exists]
  constructor
  · rintro ⟨e, s, _, h, rfl⟩
    exact ⟨e, s, binding_iff_reaches.mp h⟩
  · rintro ⟨e, s, h⟩
    exact ⟨e, s, o, binding_iff_reaches.mpr h, rfl⟩

theorem accepted_exact (ok : r.judge = .Accept) :
    o ∈ r.listed ↔ ∃ e s, r.Reaches e s o := by
  rw [← required_iff_reached]
  unfold judge at ok
  split at ok
  · contradiction
  split at ok
  · contradiction
  next complete =>
    split at ok
    · contradiction
    next precise =>
      simp only [Bool.or_eq_true, Bool.not_eq_true', not_or, Bool.not_eq_false,
        List.all_eq_true, List.contains_iff_mem] at precise complete
      exact ⟨precise.1 o, complete.2 o⟩

/-- A single entry per typed object, retaining each originating export and site. -/
def admitted (r : Input) (o : Object) : Option (List (Export × Use)) :=
  if r.judge == .Accept && r.listed.contains o then
    some (r.bindings.filter fun b => b.2.2 == o)
  else none

theorem admission_domain (ok : r.judge = .Accept) :
    (r.admitted o).isSome ↔ ∃ e s, r.Reaches e s o := by
  simp [admitted, ok, ← accepted_exact ok]

theorem sharing_preserves_all (ok : r.judge = .Accept)
    {e₁ e₂ : Export} {s₁ s₂ : Site} (a : r.Reaches e₁ s₁ o) (b : r.Reaches e₂ s₂ o) :
    ∃ row, r.admitted o = some row ∧ (e₁, s₁, o) ∈ row ∧ (e₂, s₂, o) ∈ row ∧
      ∀ e s p, (e, s, p) ∈ row ↔ p = o ∧ r.Reaches e s p := by
  have listed := (accepted_exact ok).mpr ⟨e₁, s₁, a⟩
  refine ⟨r.bindings.filter (fun b => b.2.2 == o), ?_, ?_, ?_, ?_⟩
  · simp [admitted, ok, listed]
  · simp [binding_iff_reaches, a]
  · simp [binding_iff_reaches, b]
  · intro e s p
    simp [binding_iff_reaches, and_comm]

theorem accepted_bindings (ok : r.judge = .Accept) :
    (∀ e ∈ r.exports, r.validExport e) ∧ (∀ g ∈ r.groups, r.validGroup g) ∧ r.unique := by
  unfold judge at ok
  split at ok <;> try contradiction
  split at ok <;> try contradiction
  split at ok <;> try contradiction
  split at ok <;> try contradiction
  split at ok <;> try contradiction
  next valid single =>
    simp only [Bool.or_eq_true, Bool.not_eq_true', not_or, Bool.not_eq_false,
      List.all_eq_true] at valid single
    exact ⟨valid.1, valid.2, single⟩

theorem accepted_slots (ok : r.judge = .Accept) {g : Group} (hg : g ∈ r.groups)
    {m : Member} (hm : m ∈ g.members) :
    ∃ b, r.body m.body = some b ∧ b.slots.length = m.bindings.length ∧
      ∀ pair ∈ b.slots.zip m.bindings, r.validSlot g.hash pair.1 pair.2 := by
  have groupOK := (accepted_bindings ok).2.1 g hg
  simp only [validGroup, Bool.and_eq_true, List.all_eq_true] at groupOK
  simpa [Option.any_eq_true, List.all_eq_true, Prod.forall] using groupOK.2 m hm

end Places.Recipe.Input

namespace Places.Recipe

inductive Mode
  | dedicated | recording | packed
deriving DecidableEq

structure Assembly where
  recipe : Digest
  admittedLength : Nat
  decodedBytes : Nat
  toolchain : Digest
  links : List Digest
  product : Digest
  mode : Mode

abbrev Payload := Digest × Nat × Nat × Digest × List Digest × Digest × Mode

def Assembly.payload (a : Assembly) : Payload :=
  (a.recipe, a.admittedLength, a.decodedBytes, a.toolchain, a.links, a.product, a.mode)

theorem distinct_assemblies (hash : Payload → Digest)
    (injective : ∀ x y, hash x = hash y → x = y) {a b : Assembly} (different : a ≠ b) :
    hash a.payload ≠ hash b.payload := by
  intro same
  apply different
  have eq := injective _ _ same
  cases a
  cases b
  simpa [Assembly.payload] using eq

end Places.Recipe
