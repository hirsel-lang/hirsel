import OwnSoundness.Sound
import OwnSoundness.Exec
import OwnSoundness.ExplicitDrop
import OwnSoundness.ShippingBinding

/-!
# The statements of the headline theorems

Each `example` restates the full type of a theorem `README.md` lists under "What is
proved" and proves it by that theorem. Weakening a statement, or removing the theorem,
fails this file and so `lake build`; the axiom audit in `OwnSoundness.lean` does not catch
a weaker statement that rests on the same axioms. Change a statement here only together
with the theorem and the README.
-/

namespace Hirsel.CoreIR.Own

example {P : Prog} (hacc : Accepted P) (k : Fault) : ¬ Reachable P (.fault k) :=
  sound hacc k

example {P : Prog} (hacc : Accepted P) : ¬ Reachable P (.fault .doubleDrop) :=
  no_double_drop hacc

example {P : Prog} (hacc : Accepted P) : ¬ Reachable P (.fault .useAfterDrop) :=
  no_use_after_drop hacc

example {P : Prog} (hacc : Accepted P) : ¬ Reachable P (.fault .viewDrop) :=
  no_view_drop hacc

example {P : Prog} (hacc : Accepted P) : ¬ Reachable P (.fault .danglingView) :=
  no_dangling_view hacc

example {P : Prog} (hacc : Accepted P) : ¬ Reachable P (.fault .doubleConsume) :=
  no_double_consume hacc

example {P : Prog} (hacc : Accepted P) : ¬ Reachable P (.fault .forgedOwner) :=
  no_forged_owner hacc

example {P : Prog} (hacc : Accepted P) : ¬ Reachable P (.fault .staleBorrow) :=
  no_stale_borrow hacc

example {P : Prog} (hacc : Accepted P) : ¬ Reachable P (.fault .deadElement) :=
  no_dead_element hacc

example {P : Prog} {start : Nat → Option AState} (hv : validate P start = true)
    {c c' : Cfg} (hinv : Inv P start c) (hstep : Step P c c') : Inv P start c' :=
  preservation hv hinv hstep

example {P : Prog} {σ : Store} {s : AState} {act : Act} {res : Res}
    (hwf : P.wf = true) (hact : act ∈ P.allActs) (h : Abs P σ s) (hH : Heap P σ s)
    (hho : σ.hole = s.hole) (hc : checkAct P s act = true) (hstep : ActStep P σ act res) :
    res.Good P (applyAct P s act) :=
  act_sound hwf hact h hH hho hc hstep

example {P : Prog} {σ : Store} {s : AState} {args : List (Nat × Src)}
    (hwf : P.wf = true) (hargs : ∀ ws, ws ∈ args → P.wfArg ws.1 ws.2 = true)
    (h : Abs P σ s) : Abs P (σ.enter args) (transfer P s args) :=
  enter_sound hwf hargs h

example {P : Prog} {σ : Store} {s : AState} {e : Edge} (hwf : P.wf = true)
    (hargs : ∀ ws, ws ∈ e.args → P.wfArg ws.1 ws.2 = true)
    (hgv : ∀ g, g ∈ e.gives → P.wfGive g = true) (h : Abs P σ s)
    (hH : Heap P σ s) (hok : giveOk P s e = true) :
    Abs P (σ.pass e) (pass P s e) ∧ Heap P (σ.pass e) (pass P s e) :=
  pass_sound hwf hargs hgv h hH hok

example {P : Prog} {σ : Store} {s : AState} (f : Nat) (h : Abs P σ s) :
    Abs P σ (refine P s f (σ.flag f)) :=
  refine_sound f h

example {P : Prog} {k : Fault} (wr : Bool) (ms : List Move)
    (h : (exec P wr ms (.run 0 0 (Store.entry P wr))).faultOf = some k) :
    Reachable P (.fault k) :=
  reach_of_exec wr ms h

open ExplicitDrop in
example {view : Bool} {ops : List Op} {events : List Event} (h : trace view ops = .ok events) :
    Accepted (body view ops) ∧ events.count .finalize = 1 :=
  accepted_once h

open ExplicitDrop in
example {view : Bool} {ops : List Op} {k : Fault} (h : trace view ops = .error k) :
    Reachable (body view ops) (.fault k) ∧ ¬ Accepted (body view ops) :=
  fault_rejected h

open ShippingBinding in
example {t e : BranchOp} {a : AfterOp} {evT evE : List JoinEvent}
    (h : checkJoin t e a = .ok (evT, evE)) :
    Accepted (joinProg t e a) ∧
    evT.count .finalize = evT.count .create ∧
    evE.count .finalize = evE.count .create :=
  join_accepted_sound h

open ShippingBinding in
example {t e : BranchOp} {a : AfterOp} {k : Fault}
    (h : checkJoin t e a = .error k) :
    Reachable (joinProg t e a) (.fault k) ∧ ¬ Accepted (joinProg t e a) :=
  join_refused_faults h

open ShippingBinding in
example {c : PtrJoinCase} (h : ptrJoinVerdict c = .ok ()) :
    Accepted (ptrJoinProg c) :=
  ptr_join_accepted_sound h

open ShippingBinding in
example {c : PtrJoinCase} {k : Fault} (h : ptrJoinVerdict c = .error k) :
    Reachable (ptrJoinProg c) (.fault k) ∧ ¬ Accepted (ptrJoinProg c) :=
  ptr_join_refused_faults h

open ShippingBinding in
example {c : AnchorCase} (h : anchorVerdict c = .ok ()) :
    Accepted (anchorProg c) :=
  anchor_accepted_sound h

open ShippingBinding in
example {c : AnchorCase} {k : Fault} (h : anchorVerdict c = .error k) :
    Reachable (anchorProg c) (.fault k) ∧ ¬ Accepted (anchorProg c) :=
  anchor_refused_faults h

open ShippingBinding in
example {c : FailCase} {evOk evFail : List FailEvent}
    (h : failVerdict c = .ok (evOk, evFail)) :
    Accepted (failProg c) ∧ evOk.count .finalize = 1 ∧ evFail.count .finalize = 1 :=
  fail_path_accepted_sound h

open ShippingBinding in
example {c : FailCase} {k : Fault} (h : failVerdict c = .error k) :
    Reachable (failProg c) (.fault k) ∧ ¬ Accepted (failProg c) :=
  fail_path_refused_faults h

open ShippingBinding in
example (expected actual : CheckedBinding) :
    expected.matches actual = true ↔ expected.wellFormed = true ∧ expected = actual :=
  binding_matches_iff expected actual

namespace ShippingBinding.Transfer

variable {e : Entry} {s t : State} {c : Crossing} {i j : Site} {a : Allocator}

example (h : Reached e s) (live : s.discards = []) :
    ∃ k, s.holds k ∧ ∀ l, s.holds l → l = k :=
  single_custodian h live

example (h : Reached e s) (hi : s.writer i) (hj : s.writer j) : i = j :=
  at_most_one_writer h hi hj

example (life : AllocatorLifetime a e.block) (h : Reached e s)
    (held : s.holds c.source) (ok : s.attempt c = (none, t)) :
    t.observe c.dest = (s.observe c.source).map Logical.replace ∧
    t.observe c.source = none ∧ t.holds c.dest ∧
    t.capacity = t.value.length ∧ (∀ k, t.slots k ≠ some s.generation) ∧
    t.block = s.block ∧ (∀ worker, a.inspect t.block worker t.discards = some s.block) :=
  logical_replacement life h held ok

example (h : Reached e s) :
    s.total = e.start.total ∧ s.ledger.cores + s.ledger.lent = e.cores ∧
    (s.ledger.issued.map Refund.generation).Nodup :=
  funding_conserved h

example (h : Reached e s) (held : s.holds c.source)
    (ok : s.attempt c = (none, t)) {p : Payer} (paid : c.source.payer = some p) :
    t.ledger.issued = ⟨s.generation, p, s.block.charge⟩ :: s.ledger.issued ∧
    (t.ledger.issued.map Refund.generation).count s.generation = 1 :=
  committed_refund h held ok paid

example {r : Refusal} (refused : s.attempt c = (some r, t)) : t = s :=
  refusal_identity refused

example (h : Reached e s) : s.discards.length ≤ 1 :=
  release_at_most_once h

example (life : AllocatorLifetime a e.block) (h : Reached e s) (held : s.holds i) (w : Nat) :
    (s.cleanup i w).discards = [w] ∧ (∀ k, ¬(s.cleanup i w).holds k) ∧
    (∀ observer, a.inspect (s.cleanup i w).block observer (s.cleanup i w).discards = none) :=
  terminal_release life h held w

private def row : Entry where
  block := ⟨4096, 1, 2, 8, 3, 24, 16⟩
  value := [1, 2, 3]
  capacity := 3
  exactCapacity := rfl
  sender := ⟨312, 0⟩
  receiver := ⟨15, 1⟩
  room := 16
  cores := 1
  nonempty := by decide
  extent := rfl
  charge := rfl

private def send : Crossing := .send .sender 16 true true false
private def queued := row.start.commit send
private def receive : Crossing := .receive .receiver false

example :
    let s := row.start
    let noCore := { s with ledger.cores := 0 }
    s.attempt (.send .sender 16 true false false) = (some .full, s) ∧
    s.attempt (.send .sender 15 false true false) = (some .closed, s) ∧
    s.attempt (.send .sender 15 true true false) = (some .bounds, s) ∧
    s.attempt (.send .sender 16 true true true) = (some .cancelledWait, s) ∧
    queued.attempt (.receive .receiver true) = (some .cancelledWait, queued) ∧
    noCore.attempt (.input 17 8 true) = (some (.capacity 1 0), noCore) ∧
    s.attempt (.input 17 8 true) = (some (.capacity 313 312), s) ∧
    s.attempt (.input 15 8 true) = (some (.capacity 16 15), s) :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

example :
    Reached row queued ∧ queued.attempt receive = (some (.capacity 16 15), queued) ∧
    (queued.cleanup .queue 7).ledger.issued = [⟨0, .unit .sender, 16⟩] ∧
    (queued.cleanup .queue 7).ledger.room = 16 := by
  exact ⟨.transfer (c := send) (r := none) .start rfl rfl, rfl, rfl, rfl⟩

example :
    let ready := { queued with ledger := queued.ledger.drain (.unit .receiver) }
    let arrived := ready.commit receive
    let edited := { arrived with value := [1, 42, 3] }
    let forward := Crossing.send .receiver 16 true true false
    let next := edited.commit forward
    Reached row next ∧ next.observe .queue = some ⟨3, [1, 42, 3], 3⟩ ∧
    next.ledger.issued = [⟨2, .unit .receiver, 16⟩, ⟨0, .unit .sender, 16⟩] := by
  intro ready arrived edited forward next
  have sent : Reached row queued := .transfer (c := send) (r := none) .start rfl rfl
  have got : Reached row arrived :=
    .transfer (c := receive) (r := none) (sent.drain (.unit .receiver)) rfl rfl
  have wrote : Reached row edited := .write (i := .localUnit .receiver) got ⟨rfl, rfl⟩ rfl
  exact ⟨.transfer (c := forward) (r := none) wrote rfl rfl, rfl, rfl⟩

example (dedicated : Bool) :
    let input := Crossing.input 16 8 dedicated
    let child := row.start.commit input
    let result := child.commit (.result .success)
    let abandoned := result.cleanup .handoff 9
    Reached row abandoned ∧ Reached row result.join ∧
    child.attempt (.result .failed) = (some .failedHelper, child) ∧
    child.attempt (.result .cancelled) = (some .cancelledHelper, child) ∧
    abandoned.discards = [9] ∧ abandoned.ledger.cores = 1 ∧
    abandoned.ledger.sender.drain.free = 328 ∧
    result.join.observe (.localUnit .sender) = some ⟨2, [1, 2, 3], 3⟩ := by
  intro input child result abandoned
  have spawned : Reached row child := by
    refine .transfer (c := input) (r := none) .start rfl ?_
    cases dedicated <;> rfl
  have done : Reached row result :=
    .transfer (c := .result .success) (r := none) spawned rfl rfl
  refine ⟨.drop (i := .handoff) done rfl, .join done rfl, rfl, rfl, rfl, ?_, ?_, rfl⟩
  · cases dedicated <;> rfl
  · cases dedicated <;> decide +kernel

end ShippingBinding.Transfer

end Hirsel.CoreIR.Own
