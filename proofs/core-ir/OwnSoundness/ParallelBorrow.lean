import OwnSoundness.FieldBorrow

/-!
# Simultaneous field borrows and lexical scope containment

Extends `FieldBorrow` from a single loan/mutation pair to:
1. Two simultaneous field borrows (`view1`, `view2`) anchored at arbitrary finite
   paths `origin1`, `origin2` under two writes `target1`, `target2` on the same
   receiver: pairwise disjointness (`apart`) implies `Accepted` and fault-freedom,
   while any of the four possible overlaps reaches `.fault .danglingView` and rules
   out `Accepted`.
2. Partitioned mutable splits (`apart w1 w2`): any places covered by disjoint
   mutable partitions never alias and admit bidirectional disjoint writes.
3. Region / lexical scope lifetime containment: both directly in `OwnSoundness.Model`
   (LIFO pointer walk vs `.staleBorrow` on premature `dead`; LIFO view use vs
   `.danglingView` on premature outer `drop`) and in an unbounded lexical scope
   stack over arbitrary nesting depth.
-/

namespace Hirsel.CoreIR.Own.ParallelBorrow

open FieldBorrow

private def view1 : Pl := ⟨2, [], false⟩
private def view2 : Pl := ⟨3, [], false⟩

/-- Slot 0 is the receiver, slot 1 another owner, slots 2 and 3 two live views.
Addresses 0 and 1 write `target1` and `target2`; addresses 2 and 3 read `view1`
and `view2`. -/
def parallelProgram (origin1 origin2 : Pl) (target1 target2 : FieldPath) : Prog where
  slots := 4
  roots := 4
  views := []
  joins := []
  under := fun _ => []
  names := fun
    | 0 => [place target1]
    | 1 => [place target2]
    | 2 => [view1]
    | _ => [view2]
  base := fun _ => none
  sole := fun _ => false
  tracked := [view1, view2]
  cells := [.pair view1 none, .pair view2 none]
  borrows := [⟨[view1], [origin1]⟩, ⟨[view2], [origin2]⟩]
  reads := []
  blocks := [⟨[], .other [.lend 0, .lend 1, .write 0, .write 1, .use 2, .use 3] []⟩]
  owned := []
  nulls := []

/-- Two simultaneous writes disjoint from both live borrow origins are `Accepted`
and reach no fault. -/
theorem parallel_disjoint_writes {origin1 origin2 : Pl} {target1 target2 : FieldPath}
    (h11 : overlap origin1 (place target1) = false)
    (h12 : overlap origin1 (place target2) = false)
    (h21 : overlap origin2 (place target1) = false)
    (h22 : overlap origin2 (place target2) = false) :
    Accepted (parallelProgram origin1 origin2 target1 target2) ∧
    ∀ k, ¬ Reachable (parallelProgram origin1 origin2 target1 target2) (.fault k) := by
  suffices ha : Accepted (parallelProgram origin1 origin2 target1 target2) from ⟨ha, sound ha⟩
  let P := parallelProgram origin1 origin2 target1 target2
  let s1 := applyAct P AState.init (.lend 0)
  let s2 := applyAct P s1 (.lend 1)
  have noSeed1 : P.seeds s2.lend (rewrites P 0) = [] := by
    simp [Prog.seeds, rewrites, P, parallelProgram, h11, h21]
  have inv1 : invalidate P s2 (rewrites P 0) = mark P s2 [] Bits.drops false := by
    unfold invalidate reach
    rw [noSeed1]
    rfl
  let s3 := applyWrite P s2 0
  have noSeed2 : P.seeds s3.lend (rewrites P 1) = [] := by
    simp [Prog.seeds, rewrites, P, parallelProgram, h12, h22]
  have inv2 : invalidate P s3 (rewrites P 1) = mark P s3 [] Bits.drops false := by
    unfold invalidate reach
    rw [noSeed2]
    rfl
  have ok2 : checkAct P (applyWrite P s3 1) (.use 2) = true := by
    unfold applyWrite havoc
    rw [inv2]
    dsimp only [s3]
    unfold applyWrite havoc
    rw [inv1]
    rfl
  have ok3 : checkAct P (applyWrite P s3 1) (.use 3) = true := by
    unfold applyWrite havoc
    rw [inv2]
    dsimp only [s3]
    unfold applyWrite havoc
    rw [inv1]
    rfl
  refine ⟨fun _ => some AState.init, ?_⟩
  suffices acts : checkActs P AState.init [.lend 0, .lend 1, .write 0, .write 1, .use 2, .use 3] = true by
    change (P.wf && AState.init.le P AState.init &&
      (blockOk P AState.init ⟨[], .other [.lend 0, .lend 1, .write 0, .write 1, .use 2, .use 3] []⟩ &&
        true && true)) = true
    simp only [blockOk, termOk, show applyInsts P AState.init [] = AState.init from rfl, acts]
    rfl
  simp only [checkActs, checkAct, Bool.true_and, Bool.and_true, applyAct]
  exact Bool.and_eq_true _ _ |>.mpr ⟨ok2, ok3⟩

private theorem parallel_write_step {origin1 origin2 target1 target2 : FieldPath}
    (a : Nat) (target : FieldPath)
    (hname : (parallelProgram (place origin1) (place origin2) target1 target2).names a = [place target])
    (σ : Store) (on0 : σ.loan 0 = true) (on1 : σ.loan 1 = true) :
    let P := parallelProgram (place origin1) (place origin2) target1 target2
    ∃ σ', ActStep P σ (.write a) (.ok σ') ∧
      σ'.loan 0 = σ.loan 0 ∧ σ'.loan 1 = σ.loan 1 ∧
      (overlap (place origin1) (place target) = true → σ'.st view1 = .dangling) ∧
      (overlap (place origin2) (place target) = true → σ'.st view2 = .dangling) ∧
      (σ.st view1 = .dangling → σ'.st view1 = .dangling) ∧
      (σ.st view2 = .dangling → σ'.st view2 = .dangling) := by
  intro P
  let seed := fun b : Borrow => b.anchor.any fun f => overlap f (place target)
  have step_succ1 : P.succs σ.loan view1 = [] := by
    simp [P, Prog.succs, Prog.seeds, Prog.lent, parallelProgram, overlap, place, view1, view2]
  have step_succ2 : P.succs σ.loan view2 = [] := by
    simp [P, Prog.succs, Prog.seeds, Prog.lent, parallelProgram, overlap, place, view1, view2]
  have succ_empty : ∀ d ∈ P.seeds σ.loan seed, P.succs σ.loan d = [] := by
    intro d hd
    simp only [P, Prog.seeds, parallelProgram, seed] at hd
    cases h1 : overlap (place origin1) (place target) <;>
      cases h2 : overlap (place origin2) (place target) <;>
      simp [h1, h2] at hd
    · exact hd.2 ▸ step_succ2
    · exact hd.2 ▸ step_succ1
    · rcases hd with ⟨_, rfl⟩ | ⟨_, rfl⟩
      · exact step_succ1
      · exact step_succ2
  have flat_nil : ∀ xs : List Pl, (∀ d ∈ xs, P.succs σ.loan d = []) →
      xs.flatMap (P.succs σ.loan) = [] := by
    intro xs hx
    induction xs with
    | nil => rfl
    | cons x xs ih =>
      simp [hx x List.mem_cons_self, ih (fun d hd => hx d (List.mem_cons_of_mem _ hd))]
  have hc : closed P σ.loan seed = true := by
    unfold closed walk
    rw [show P.borrows.length = 2 from rfl]
    have hflat : (P.seeds σ.loan seed).flatMap (P.succs σ.loan) = [] :=
      flat_nil _ succ_empty
    simp [hang, hflat]
  have hh := hung_exec (σ := σ) never hc
  let σ1 := { σ.hung P seed (fun _ => false) with flag := σ.flag }
  let σ' := Store.revive P σ1 (place target)
  have denoted : Den P σ a (some (place target)) := by
    change place target ∈ P.names a
    rw [hname]
    exact List.mem_cons_self
  have step : ActStep P σ (.write a) (.ok σ') :=
    .write (fl := σ.flag) denoted hh (fun _ _ => rfl)
  have hrev1 : P.revives (place target) view1 = false := by
    simp [Prog.revives, inside, place, view1]
  have hrev2 : P.revives (place target) view2 = false := by
    simp [Prog.revives, inside, place, view2]
  have st1 : σ'.st view1 = (σ.hung P seed (fun _ => false)).st view1 := by
    change (Store.revive P σ1 (place target)).st view1 = _
    rw [revive_st rfl, hrev1]
    rfl
  have st2 : σ'.st view2 = (σ.hung P seed (fun _ => false)).st view2 := by
    change (Store.revive P σ1 (place target)).st view2 = _
    rw [revive_st rfl, hrev2]
    rfl
  have hloan0 : σ'.loan 0 = σ.loan 0 := by
    change σ1.endLoans P (P.covers (place target)) 0 = σ.loan 0
    have hl : σ1.loan 0 = σ.loan 0 := congrFun hh.loan 0
    simp [Store.endLoans, P, parallelProgram, Prog.covers, place, view1, hl]
  have hloan1 : σ'.loan 1 = σ.loan 1 := by
    change σ1.endLoans P (P.covers (place target)) 1 = σ.loan 1
    have hl : σ1.loan 1 = σ.loan 1 := congrFun hh.loan 1
    simp [Store.endLoans, P, parallelProgram, Prog.covers, place, view2, hl]
  refine ⟨σ', step, hloan0, hloan1, ?_, ?_, ?_, ?_⟩
  · intro ho
    have hd : Dangles P σ.loan seed view1 := by
      refine ⟨view1, .direct ?_, show 2 < 4 by decide, inside_self view1⟩
      simp [P, Prog.seeds, parallelProgram, seed, on0, on1, ho]
    rw [st1]
    exact hh.hung view1 id hd
  · intro ho
    have hd : Dangles P σ.loan seed view2 := by
      refine ⟨view2, .direct ?_, show 3 < 4 by decide, inside_self view2⟩
      simp [P, Prog.seeds, parallelProgram, seed, on0, on1, ho]
    rw [st2]
    exact hh.hung view2 id hd
  · intro hst
    rw [st1]
    by_cases hd : Dangles P σ.loan seed view1
    · exact hh.hung view1 id hd
    · exact (hh.kept view1 id hd).trans hst
  · intro hst
    rw [st2]
    by_cases hd : Dangles P σ.loan seed view2
    · exact hh.hung view2 id hd
    · exact (hh.kept view2 id hd).trans hst

/-- If either write overlaps either live borrow origin (including any ancestor
or whole-receiver write), the parallel program faults with `.danglingView` and
is rejected. -/
theorem parallel_overlap_fault {origin1 origin2 target1 target2 : FieldPath}
    (h : overlap (place origin1) (place target1) = true ∨
      overlap (place origin1) (place target2) = true ∨
      overlap (place origin2) (place target1) = true ∨
      overlap (place origin2) (place target2) = true) :
    Reachable (parallelProgram (place origin1) (place origin2) target1 target2)
      (.fault .danglingView) ∧
    ¬ Accepted (parallelProgram (place origin1) (place origin2) target1 target2) := by
  let P := parallelProgram (place origin1) (place origin2) target1 target2
  suffices bad : Reachable P (.fault .danglingView) from
    ⟨bad, fun ha => no_dangling_view ha bad⟩
  let σ0 := Store.entry P false
  let σ1 := { σ0 with loan := fun j => j == 0 || σ0.loan j }
  let σ2 := { σ1 with loan := fun j => j == 1 || σ1.loan j }
  have on0 : σ2.loan 0 = true := by simp [σ2, σ1]
  have on1 : σ2.loan 1 = true := by simp [σ2]
  obtain ⟨σ3, step1, loan30, loan31, d11, d21, _, _⟩ :=
    parallel_write_step (origin1 := origin1) (origin2 := origin2)
      (target1 := target1) (target2 := target2) 0 target1 rfl σ2 on0 on1
  obtain ⟨σ4, step2, _, _, d12, d22, keep1, keep2⟩ :=
    parallel_write_step (origin1 := origin1) (origin2 := origin2)
      (target1 := target1) (target2 := target2) 1 target2 rfl σ3 (loan30.trans on0) (loan31.trans on1)
  have use1 : Den P σ4 2 (some view1) := List.mem_cons_self
  have use2 : Den P σ4 3 (some view2) := List.mem_cons_self
  have faultRest : ActsStep P σ4 [.use 2, .use 3] (.fault .danglingView) := by
    rcases h with h11 | h12 | h21 | h22
    · exact .fault (.use_dangling use1 (inside_self view1) (keep1 (d11 h11)))
    · exact .fault (.use_dangling use1 (inside_self view1) (d12 h12))
    · exact .cons .use_ok (.fault (.use_dangling use2 (inside_self view2) (keep2 (d21 h21))))
    · exact .cons .use_ok (.fault (.use_dangling use2 (inside_self view2) (d22 h22)))
  exact ⟨σ0, entry_initial P false, .tail .refl
    (.termFault (blk := ⟨[], .other [.lend 0, .lend 1, .write 0, .write 1, .use 2, .use 3] []⟩)
      rfl rfl rfl (.cons .lend (.cons .lend (.cons step1 (.cons step2 faultRest)))))⟩

private theorem overlap_symm (a b : Pl) : overlap a b = overlap b a := by
  by_cases hr : a.root = b.root
  · simp [overlap, hr, Bool.or_comm]
  · rw [overlap, overlap, beq_eq_false_iff_ne.mpr hr, beq_eq_false_iff_ne.mpr (Ne.symm hr)]
    rfl

private theorem disjoint_of_apart_places {xs ys : List FieldPath} {x y : Pl}
    (sep : apart xs ys = true) (hx : covers xs x = true) (hy : covers ys y = true) :
    overlap x y = false := by
  simp only [apart, List.all_eq_true, Bool.not_eq_true'] at sep
  simp only [covers, Bool.and_eq_true, List.any_eq_true] at hx hy
  obtain ⟨_, a, ha, ax⟩ := hx
  obtain ⟨_, b, hb, by'⟩ := hy
  apply Bool.eq_false_iff.mpr
  intro hit
  have clash : overlap (place a) (place b) = true := by
    obtain ⟨root, sub | sub⟩ := overlap_iff.mp hit
    · exact overlap_of_inside ax (inside_trans by' (inside_iff.mpr ⟨root.symm, sub⟩))
    · exact overlap_of_inside (inside_trans ax (inside_iff.mpr ⟨root, sub⟩)) by'
  exact Bool.false_ne_true ((sep a ha b hb).symm.trans clash)

/-- Disjoint mutable partitions never alias: any field place covered by `w1` is
disjoint from any field place covered by `w2`, and each partition safely accepts
a concurrent write to the other. -/
theorem split_borrows_disjoint {w1 w2 : List FieldPath} {p1 p2 : FieldPath}
    (sep : apart w1 w2 = true)
    (hp1 : covers w1 (place p1) = true) (hp2 : covers w2 (place p2) = true) :
    overlap (place p1) (place p2) = false ∧
    Accepted (FieldBorrow.program (place p1) p2 .write) ∧
    (∀ k, ¬ Reachable (FieldBorrow.program (place p1) p2 .write) (.fault k)) ∧
    Accepted (FieldBorrow.program (place p2) p1 .write) ∧
    (∀ k, ¬ Reachable (FieldBorrow.program (place p2) p1 .write) (.fault k)) := by
  have h12 : overlap (place p1) (place p2) = false :=
    disjoint_of_apart_places sep hp1 hp2
  have h21 : overlap (place p2) (place p1) = false := by
    rw [overlap_symm]
    exact h12
  obtain ⟨a1, f1⟩ := disjoint_write h12
  obtain ⟨a2, f2⟩ := disjoint_write h21
  exact ⟨h12, a1, f1, a2, f2⟩

/-! ## Lexical scope containment in `OwnSoundness.Model` -/

/-- One outer slot `0` with one borrowed pointer `0` targeting `.slot 0`.
When `lifo = true`, the inner scope walks the pointer before slot `0` ends (`dead 0`).
When `lifo = false`, slot `0` ends before the pointer walk. -/
def scopePointerProg (lifo : Bool) : Prog where
  slots := 1
  roots := 1
  views := []
  joins := []
  under := fun _ => []
  names := fun _ => []
  base := fun _ => none
  sole := fun _ => false
  tracked := []
  cells := []
  borrows := []
  reads := []
  blocks := [⟨[], .other
    (if lifo then [.point 0 (.slot 0), .live 0, .dead 0]
     else [.point 0 (.slot 0), .dead 0, .live 0]) []⟩]
  owned := []
  nulls := []
  refs := [[.slot 0]]

/-- Walking a pointer into an outer slot before its storage ends is `Accepted`
and reaches no fault. -/
theorem scope_pointer_lifo_safe :
    Accepted (scopePointerProg true) ∧
    ∀ k, ¬ Reachable (scopePointerProg true) (.fault k) := by
  suffices ha : Accepted (scopePointerProg true) from ⟨ha, sound ha⟩
  exact ⟨fun _ => some AState.init, by decide⟩

/-- Ending outer slot storage before walking a borrowed pointer into it reaches
`.fault .staleBorrow` and is rejected. -/
theorem scope_pointer_escape_fault :
    Reachable (scopePointerProg false) (.fault .staleBorrow) ∧
    ¬ Accepted (scopePointerProg false) := by
  let P := scopePointerProg false
  suffices bad : Reachable P (.fault .staleBorrow) from
    ⟨bad, fun ha => no_stale_borrow ha bad⟩
  let σ0 := Store.entry P false
  let σ1 := { σ0 with ptr := fun x => if x == 0 then σ0.aim (.slot 0) else σ0.ptr x }
  have h0 : σ0.aim (.slot 0) = .slot 0 := rfl
  have hh : Hung P (anchored 0)
      (fun p => ∃ t, t ∈ P.tracked ∧ t.root = 0 ∧ inside t p = true) σ1 σ1 := by
    refine ⟨?_, ?_, fun _ _ _ => rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩
    · intro p hp
      obtain ⟨_, ht, _⟩ := hp
      simp [P, scopePointerProg] at ht
    · intro p _ hd
      obtain ⟨d, hhang, _, _⟩ := hd
      cases hhang with
      | direct hd => simp [P, Prog.seeds, scopePointerProg] at hd
      | via _ hs => simp [P, Prog.succs, Prog.seeds, scopePointerProg] at hs
  let σ2 := { σ1 with
    loan := σ1.endLoans P fun d => d.root == 0
    ptr := fun r => if σ1.ptr r == Ptr.slot 0 then .gone else σ1.ptr r }
  have hgone : σ2.ptr 0 = .gone := by simp [σ2, σ1, h0]
  exact ⟨σ0, entry_initial P false, .tail .refl
    (.termFault (blk := ⟨[], .other [.point 0 (.slot 0), .dead 0, .live 0] []⟩) rfl rfl rfl
      (.cons .point (.cons (.dead hh) (.fault (.live_gone hgone)))))⟩

/-! ## Unbounded lexical scope stack -/

/-- A live local slot born at scope depth `depth`. -/
structure ScopeSlot where
  id : Nat
  depth : Nat
deriving DecidableEq, Repr

/-- A live borrow held in scope `holderDepth`, anchored to slot `anchorId`
at `anchorDepth`. -/
structure ScopeBorrow where
  holderDepth : Nat
  anchorId : Nat
  anchorDepth : Nat
deriving DecidableEq, Repr

/-- An unbounded stack of nested lexical scopes (`depth` open frames `0 .. depth - 1`). -/
structure ScopeStack where
  depth : Nat
  nextId : Nat
  slots : List ScopeSlot
  borrows : List ScopeBorrow
deriving DecidableEq, Repr

namespace ScopeStack

def empty : ScopeStack := ⟨0, 0, [], []⟩

def anchorAlive (s : ScopeStack) (b : ScopeBorrow) : Prop :=
  ∃ sl ∈ s.slots, sl.id = b.anchorId ∧ sl.depth = b.anchorDepth

/-- Every live slot lives inside the current stack, and every live borrow is
contained within its anchor's lifetime (`anchorDepth ≤ holderDepth < depth`)
with its anchor still alive. -/
structure WellScoped (s : ScopeStack) : Prop where
  slotsInRange : ∀ sl ∈ s.slots, sl.depth < s.depth
  borrowsContained : ∀ b ∈ s.borrows, b.anchorDepth ≤ b.holderDepth ∧ b.holderDepth < s.depth
  anchorsAlive : ∀ b ∈ s.borrows, s.anchorAlive b

def enter (s : ScopeStack) : ScopeStack :=
  { s with depth := s.depth + 1 }

def alloc (s : ScopeStack) : ScopeStack :=
  if 0 < s.depth then
    { s with
      nextId := s.nextId + 1
      slots := ⟨s.nextId, s.depth - 1⟩ :: s.slots }
  else s

def lend (s : ScopeStack) (anchor : ScopeSlot) : ScopeStack :=
  if 0 < s.depth ∧ anchor ∈ s.slots then
    { s with borrows := ⟨s.depth - 1, anchor.id, anchor.depth⟩ :: s.borrows }
  else s

/-- LIFO scope exit: drops all slots and borrows belonging to the innermost scope
`s.depth - 1` and decrements `depth`. -/
def pop (s : ScopeStack) : ScopeStack :=
  if 0 < s.depth then
    let top := s.depth - 1
    { s with
      depth := top
      slots := s.slots.filter (fun sl => sl.depth < top)
      borrows := s.borrows.filter (fun b => b.holderDepth < top) }
  else s

inductive ScopeOp where
  | enter
  | alloc
  | lend (anchor : ScopeSlot)
  | pop
deriving DecidableEq, Repr

def step (s : ScopeStack) : ScopeOp → ScopeStack
  | .enter => s.enter
  | .alloc => s.alloc
  | .lend a => s.lend a
  | .pop => s.pop

def run (s : ScopeStack) : List ScopeOp → ScopeStack
  | [] => s
  | op :: ops => (s.step op).run ops

theorem empty_wellScoped : WellScoped empty :=
  ⟨by simp [empty], by simp [empty], by simp [empty]⟩

theorem enter_preserves {s : ScopeStack} (h : WellScoped s) : WellScoped s.enter :=
  ⟨fun sl hsl => Nat.lt_succ_of_lt (h.slotsInRange sl hsl),
   fun b hb => ⟨(h.borrowsContained b hb).1, Nat.lt_succ_of_lt (h.borrowsContained b hb).2⟩,
   h.anchorsAlive⟩

theorem alloc_preserves {s : ScopeStack} (h : WellScoped s) : WellScoped s.alloc := by
  unfold alloc
  split
  · next hpos =>
    refine ⟨?_, h.borrowsContained, ?_⟩
    · intro sl hsl
      rcases List.mem_cons.mp hsl with rfl | hsl
      · dsimp only; omega
      · exact h.slotsInRange sl hsl
    · intro b hb
      obtain ⟨sl, hsl, hid, hd⟩ := h.anchorsAlive b hb
      exact ⟨sl, List.mem_cons_of_mem _ hsl, hid, hd⟩
  · exact h

theorem lend_preserves {s : ScopeStack} (h : WellScoped s) (anchor : ScopeSlot) :
    WellScoped (s.lend anchor) := by
  unfold lend
  split
  · next hok =>
    obtain ⟨hpos, ha⟩ := hok
    have hlt := h.slotsInRange anchor ha
    refine ⟨h.slotsInRange, ?_, ?_⟩
    · intro b hb
      rcases List.mem_cons.mp hb with rfl | hb
      · dsimp only; exact ⟨by omega, by omega⟩
      · exact h.borrowsContained b hb
    · intro b hb
      rcases List.mem_cons.mp hb with rfl | hb
      · exact ⟨anchor, ha, rfl, rfl⟩
      · exact h.anchorsAlive b hb
  · exact h

/-- Popping the innermost scope preserves lifetime containment and leaves every
surviving borrow's anchor strictly alive. -/
theorem pop_preserves {s : ScopeStack} (h : WellScoped s) : WellScoped s.pop := by
  unfold pop
  split
  · next hpos =>
    refine ⟨?_, ?_, ?_⟩
    · intro sl hsl
      exact of_decide_eq_true (List.mem_filter.mp hsl).2
    · intro b hb
      obtain ⟨hmem, hlt⟩ := List.mem_filter.mp hb
      exact ⟨(h.borrowsContained b hmem).1, of_decide_eq_true hlt⟩
    · intro b hb
      obtain ⟨hmem, hlt⟩ := List.mem_filter.mp hb
      have hbd : b.holderDepth < s.depth - 1 := of_decide_eq_true hlt
      have hle : b.anchorDepth ≤ b.holderDepth := (h.borrowsContained b hmem).1
      obtain ⟨sl, hsl, hid, hsd⟩ := h.anchorsAlive b hmem
      refine ⟨sl, List.mem_filter.mpr ⟨hsl, decide_eq_true (by omega)⟩, hid, hsd⟩
  · exact h

/-- Any sequence of nested enters, allocations, borrows, and LIFO pops keeps
every live borrow anchored to a live slot. -/
theorem run_preserves {s : ScopeStack} (h : WellScoped s) (ops : List ScopeOp) :
    WellScoped (s.run ops) := by
  induction ops generalizing s with
  | nil => exact h
  | cons op ops ih =>
    apply ih
    cases op with
    | enter => exact enter_preserves h
    | alloc => exact alloc_preserves h
    | lend a => exact lend_preserves h a
    | pop => exact pop_preserves h

/-- Dropping an outer slot out of LIFO order while an inner borrow still holds
it leaves that borrow dangling. -/
theorem outer_drop_dangles :
    let s := empty.run [.enter, .alloc, .enter, .lend ⟨0, 0⟩]
    let broken := { s with slots := s.slots.filter (fun sl => sl.id ≠ 0) }
    WellScoped s ∧ ¬ WellScoped broken := by
  intro s broken
  refine ⟨run_preserves empty_wellScoped _, ?_⟩
  intro hbad
  have hb : ⟨1, 0, 0⟩ ∈ broken.borrows := by decide
  obtain ⟨sl, hsl, _, _⟩ := hbad.anchorsAlive ⟨1, 0, 0⟩ hb
  simp [broken, s, run, step, enter, alloc, lend, empty] at hsl

end ScopeStack

end Hirsel.CoreIR.Own.ParallelBorrow
