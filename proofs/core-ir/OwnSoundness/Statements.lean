import OwnSoundness.Sound
import OwnSoundness.Exec
import OwnSoundness.ExplicitDrop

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

end Hirsel.CoreIR.Own
