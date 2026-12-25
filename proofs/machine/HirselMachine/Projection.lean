import HirselMachine.Admission

namespace HirselMachine
open CheckedIR X86

private theorem bind_ok {α β : Type} {x : Except String α} {k : α → Except String β} {v : β}
    (ok : (x >>= k) = .ok v) : ∃ a, x = .ok a ∧ k a = .ok v := by
  cases x with
  | error => cases ok
  | ok a => exact ⟨a, rfl, ok⟩

private theorem after_check {α β : Type} {x : Except String α} {y : Except String β} {v : β}
    (ok : (x >>= fun _ => y) = .ok v) : y = .ok v := by
  obtain ⟨_, _, h⟩ := bind_ok ok
  exact h

private theorem guard_ok {α : Type} {p : Prop} [Decidable p] {err : String}
    {x : Except String α} {v : α} (ok : (if p then .error err else x) = .ok v) :
    ¬p ∧ x = .ok v := by
  split at ok
  · cases ok
  · exact ⟨by assumption, ok⟩

private theorem scalar_places {b : Body} {extra : Nat} {vb : ValidScalarBody}
    (checked : validateScalarBody b extra = .ok vb) :
    vb.body = b ∧ b.origins.length = b.insts.length ∧ b.raises.length = b.blocks.length := by
  unfold validateScalarBody at checked
  obtain ⟨_, checked⟩ := guard_ok checked
  obtain ⟨origins, checked⟩ := guard_ok checked
  obtain ⟨raises, checked⟩ := guard_ok checked
  repeat first | replace checked := (guard_ok checked).2 | replace checked := after_check checked
  dsimp only at checked
  split at checked
  · cases checked
    exact ⟨rfl, by simpa using origins, by simpa using raises⟩
  · cases checked

private theorem scalar_checked {ev : DefinitionEvidence} {selector result : String}
    {params : List String} {vb : ValidScalarBody}
    (ok : validateDefinition ev selector params result = .ok vb) :
    vb.body = ev.body ∧ ev.body.origins.length = ev.body.insts.length ∧
      ev.body.raises.length = ev.body.blocks.length := by
  unfold validateDefinition at ok
  repeat first | replace ok := (guard_ok ok).2 | replace ok := after_check ok
  obtain ⟨_, checked, ok⟩ := bind_ok ok
  split at ok
  · cases ok
  cases (guard_ok ok).2
  exact scalar_places checked

/-- Both calling conventions validate the original definition before comparing its projection. -/
theorem fits_checked {b : EvidenceBundle} {selector result : String} {inputs : Inputs}
    {subject : Body} (h : fits b selector inputs result subject = true) :
    b.target = target ∧ ∃ ev, Decode.findDefinition b selector = .ok ev ∧
      ev.body.origins.length = ev.body.insts.length ∧ ev.body.raises.length = ev.body.blocks.length ∧
      placeless ev.body = subject ∧
      match inputs with
      | .bytes => Borrow.valid ev selector = true
      | .words arity => ∃ vb,
          validateDefinition ev selector (List.replicate arity "u64") result = .ok vb ∧
          vb.body = ev.body ∧ vb.extra = 0 := by
  unfold fits at h
  obtain ⟨machine, h⟩ := Bool.and_eq_true_iff.1 h
  split at h
  · cases h
  rename_i ev found
  refine ⟨eq_of_beq machine, ev, found, ?_⟩
  cases inputs with
  | bytes =>
    obtain ⟨valid, same⟩ := Bool.and_eq_true_iff.1 h
    have checks := valid
    simp only [Borrow.valid, Bool.and_eq_true, beq_iff_eq] at checks
    obtain ⟨⟨⟨⟨⟨_, origins⟩, raises⟩, _⟩, _⟩, _⟩ := checks
    exact ⟨origins, raises, of_decide_eq_true same, valid⟩
  | words arity =>
    dsimp only at h
    split at h
    · cases h
    rename_i vb valid
    obtain ⟨same, whole⟩ := of_decide_eq_true h
    obtain ⟨body, origins, raises⟩ := scalar_checked valid
    rw [body] at same
    exact ⟨origins, raises, same, vb, valid, body, whole⟩

theorem malformed_places_refused {b : EvidenceBundle} {selector : String} {ev : DefinitionEvidence}
    (found : Decode.findDefinition b selector = .ok ev)
    (bad : ev.body.origins.length ≠ ev.body.insts.length ∨
      ev.body.raises.length ≠ ev.body.blocks.length)
    (inputs : Inputs) (result : String) (subject : Body) :
    fits b selector inputs result subject = false := by
  apply Bool.eq_false_iff.2
  intro h
  obtain ⟨_, _, found', origins, raises, _⟩ := fits_checked h
  cases found.symm.trans found'
  exact bad.elim (· origins) (· raises)

private theorem block_placeless (b : Body) (xs : List Byte) (pc : Nat) (s : Borrow.State) :
    Borrow.block (placeless b) xs pc s = Borrow.block b xs pc s := by
  have same : Borrow.step (placeless b) xs = Borrow.step b xs := by
    funext state inst
    cases inst <;> rfl
  unfold Borrow.block
  rw [same]
  rfl

theorem returns_of_placeless_eq {a b : Body} {xs : List Byte} {n pc s}
    (same : placeless a = placeless b) (h : Borrow.Returns a xs n pc s) :
    Borrow.Returns b xs n pc s := by
  have block p st : Borrow.block a xs p st = Borrow.block b xs p st := by
    rw [← block_placeless a, ← block_placeless b, same]
  induction h with
  | ret h => exact .ret (by rwa [← block])
  | next h _ ih => exact .next (by rwa [← block]) ih

end HirselMachine
