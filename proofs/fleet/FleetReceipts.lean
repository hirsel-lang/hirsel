import Lean

set_option warningAsError true

/- The parent map is durable before submission. A slot identifies a parent
and logical child. Intent includes the Catalog, role, operation, predecessor
and reviewed digest. The Catalog atomically checks the scoped receipt and
appends the effect with it. Recovery queries that map, independently of any
late delivery. The producer's persistence and recovery observations are open. -/
namespace FleetReceipts

variable {ι : Type}

structure Intent (ι : Type) where
  slot : ι
  catalog : ι
  child : ι
  role : ι
  operation : ι
  predecessor : ι
  digest : ι

def key (i : Intent ι) := (i.catalog, i.child)

structure State (ι : Type) where
  persisted : Bool
  active : Option (Intent ι)
  effects : List (Intent ι)
  ambiguous : Bool

abbrev MapOf (ι : Type) := ι → Option (Intent ι)

inductive Step (fresh : Bool) (saved : MapOf ι) : State ι → State ι → Prop
  | reviewed (s) : Step fresh saved s {s with persisted := true}
  | submit (s : State ι) (i : Intent ι) (durable : s.persisted)
      (mapped : saved i.slot = some i) :
      Step fresh saved s {s with active := some i}
  | commit (s : State ι) (i : Intent ι) (approvedBy : ι)
      (authority : approvedBy = i.catalog) (active : s.active = some i)
      (absent : key i ∉ s.effects.map key) :
      Step fresh saved s {s with effects := i :: s.effects, ambiguous := true}
  | loseReply (s : State ι) (lost : s.ambiguous) : Step fresh saved s s
  | crash (s) : Step fresh saved s {s with active := none}
  | resume (s : State ι) (i : Intent ι) (durable : s.persisted)
      (mapped : saved i.slot = some i ∨ (fresh = true ∧ s.ambiguous)) :
      Step fresh saved s {s with active := some i}
  | reconcile (s : State ι) (i : Intent ι) (query : s.active = some i) (found : i ∈ s.effects) :
      Step fresh saved s {s with ambiguous := false}
  | refuse (s) : Step fresh saved s {s with active := none}
  | deliver (s : State ι) (i : Intent ι) (committed : i ∈ s.effects) : Step fresh saved s s

inductive Reach (fresh : Bool) (saved : MapOf ι) : State ι → Prop
  | init : Reach fresh saved ⟨false, none, [], false⟩
  | next {s t} : Reach fresh saved s → Step fresh saved s t → Reach fresh saved t

def Inv (saved : MapOf ι) (s : State ι) :=
  (∀ i, s.active = some i → s.persisted ∧ saved i.slot = some i) ∧
  (∀ i ∈ s.effects, saved i.slot = some i) ∧
  (s.effects.map key).Nodup ∧ (s.effects.map Intent.slot).Nodup

theorem preserve {saved : MapOf ι} {s t : State ι} (h : Step false saved s t)
    (ih : Inv saved s) : Inv saved t := by
  obtain ⟨active, logged, keys, slots⟩ := ih
  cases h with
  | reviewed => exact ⟨fun i a => ⟨rfl, (active i a).2⟩, logged, keys, slots⟩
  | submit i durable mapped =>
    exact ⟨by simpa using And.intro durable mapped, logged, keys, slots⟩
  | resume i durable mapped =>
    simp at mapped
    exact ⟨by simpa using And.intro durable mapped, logged, keys, slots⟩
  | crash | refuse => exact ⟨by simp, logged, keys, slots⟩
  | loseReply | reconcile | deliver => exact ⟨active, logged, keys, slots⟩
  | commit i _ _ a absent =>
    have bound := (active i a).2
    have unused : i.slot ∉ s.effects.map Intent.slot := by
      intro used
      obtain ⟨j, mem, same⟩ := List.mem_map.mp used
      have eq := logged j mem
      rw [same, bound] at eq
      exact absent (List.mem_map.mpr ⟨j, mem, congrArg key (Option.some.inj eq).symm⟩)
    exact ⟨active, by simp [bound]; exact logged, List.nodup_cons.mpr ⟨absent, keys⟩,
      List.nodup_cons.mpr ⟨unused, slots⟩⟩

theorem ReceiptUnique {saved : MapOf ι} {s : State ι} (h : Reach false saved s) :
    Inv saved s := by
  induction h with
  | init => simp [Inv]
  | next _ step ih => exact preserve step ih

theorem FreshNegative :
    ∃ saved : MapOf Nat, ∃ s, Reach true saved s ∧ ¬ (s.effects.map Intent.slot).Nodup := by
  let i : Intent Nat := ⟨0, 1, 2, 3, 4, 5, 6⟩
  let j := {i with child := 7}
  let saved : MapOf Nat := fun _ => some i
  have review := Reach.next (saved := saved) (fresh := true) .init (.reviewed _)
  have first := Reach.next review (.submit _ i rfl rfl)
  have committed := Reach.next first (.commit _ i 1 rfl rfl (by simp))
  have lost := Reach.next committed (.loseReply _ rfl)
  have restart := Reach.next lost (.crash _)
  have retry := Reach.next restart (.resume _ j rfl (.inr ⟨rfl, rfl⟩))
  exact ⟨saved, _, .next retry (.commit _ j 1 rfl rfl (by simp [key, i, j])), by simp [j]⟩

end FleetReceipts
