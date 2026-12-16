import OwnSoundness.Fixture

namespace Hirsel.CoreIR.Own.ExplicitDrop

inductive Op where
  | read
  | drop
  | move
deriving Repr

inductive Event where
  | read
  | moved
  | finalize
  | leaving
  | returned
deriving DecidableEq, Repr

/-- One resource passed to a generic function, then the end of the caller's scope.
A move transfers cleanup to a fresh local. A view leaves cleanup with the caller. -/
def trace (view : Bool) : List Op → Except Fault (List Event)
  | [] => .ok (if view then [.leaving, .returned, .finalize] else [.leaving, .finalize, .returned])
  | .read :: rest => (trace view rest).map (.read :: ·)
  | op :: rest =>
    if view then .error .viewDrop
    else match rest with
      | .read :: _ => .error .useAfterDrop
      | _ :: _ => .error .doubleDrop
      | [] => match op with
        | .move => .ok [.moved, .leaving, .finalize, .returned]
        | _ => .ok [.finalize, .leaving, .returned]

/-- At the source place both forms of take end the value's lifetime. -/
def Op.act : Op → Act
  | .read => .use 0
  | .move | .drop => .drop 0

def body (view : Bool) (ops : List Op) : Prog where
  slots := 0
  roots := 1
  views := [view]
  joins := []
  under := fun _ => [⟨0, [], false⟩]
  names := fun _ => [⟨0, [], false⟩]
  base := fun _ => some (0, ⟨[], false⟩)
  sole := fun _ => false
  tracked := [⟨0, [], false⟩]
  cells := [.pair ⟨0, [], false⟩ none]
  borrows := []
  reads := []
  blocks := [⟨[], .other (ops.map Op.act) []⟩]
  owned := []
  nulls := []

private theorem trace_checks {view : Bool} {ops : List Op} {events : List Event}
    (program : List Op) (h : trace view ops = .ok events) :
    events.count .finalize = 1 ∧ checkActs (body view program) AState.init (ops.map Op.act) = true := by
  induction ops generalizing events with
  | nil => cases view <;> cases h <;> exact ⟨rfl, rfl⟩
  | cons op rest ih =>
    cases op with
    | read =>
      rw [trace] at h
      cases ht : trace view rest with
      | error => rw [ht] at h; contradiction
      | ok es =>
        rw [ht] at h
        cases h
        obtain ⟨hc, hok⟩ := ih ht
        exact ⟨by simpa [List.count_cons] using hc, hok⟩
    | drop | move =>
      cases view <;> cases rest with
      | nil => cases h <;> exact ⟨rfl, rfl⟩
      | cons next _ => cases next <;> cases h

private theorem fault_exec {view : Bool} {ops : List Op} {k : Fault} (program : List Op)
    (h : trace view ops = .error k) :
    execActs (body view program) false (Store.entry (body view program) false) (ops.map Op.act) =
      some (.fault k) := by
  induction ops with
  | nil => cases h
  | cons op rest ih =>
    cases op with
    | read =>
      rw [trace] at h
      cases ht : trace view rest with
      | ok => rw [ht] at h; contradiction
      | error =>
        rw [ht] at h
        cases h
        exact ih ht
    | drop | move =>
      cases view <;> cases rest with
      | nil => cases h <;> rfl
      | cons next _ => cases next <;> cases h <;> rfl

theorem fault_rejected {view : Bool} {ops : List Op} {k : Fault}
    (h : trace view ops = .error k) :
    Reachable (body view ops) (.fault k) ∧ ¬ Accepted (body view ops) := by
  suffices hf : Reachable (body view ops) (.fault k) from ⟨hf, rejected hf⟩
  exact ⟨_, entry_initial _ false, .tail .refl
    (.termFault (blk := ⟨[], .other (ops.map Op.act) []⟩) (edges := []) rfl rfl rfl
      (execActs_sound _ _ _ (fault_exec ops h)))⟩

theorem accepted_once {view : Bool} {ops : List Op} {events : List Event}
    (h : trace view ops = .ok events) : Accepted (body view ops) ∧ events.count .finalize = 1 := by
  obtain ⟨hc, hok⟩ := trace_checks ops h
  refine ⟨⟨fun _ => some AState.init, ?_⟩, hc⟩
  let p := body view ops
  have acts : p.allActs.all p.wfAct = true := by
    apply List.all_eq_true.mpr
    intro a ha
    simp [p, Prog.allActs, body] at ha
    obtain ⟨op, _, rfl⟩ := ha
    cases op <;> rfl
  have addrs : p.addrs.all p.wfAddr = true := List.all_eq_true.mpr fun _ _ => rfl
  have hwf : p.wf = true := by
    unfold Prog.wf
    rw [acts, addrs]
    rfl
  change validate p _ = true
  unfold validate
  simp only [Bool.and_eq_true]
  refine ⟨⟨hwf, rfl⟩, ?_⟩
  change ((blockOk p AState.init ⟨[], .other (ops.map Op.act) []⟩ && true) && true) = true
  simp only [blockOk, termOk, applyInsts, List.foldl_nil, instsOk, List.all_nil, Bool.true_and, Bool.and_true]
  exact hok

/-- info: 'Hirsel.CoreIR.Own.ExplicitDrop.accepted_once' depends on axioms: [propext, Quot.sound] -/
#guard_msgs in
#print axioms accepted_once

/--
info: 'Hirsel.CoreIR.Own.ExplicitDrop.fault_rejected' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs in
#print axioms fault_rejected

end Hirsel.CoreIR.Own.ExplicitDrop
