import OwnSoundness.Fixture

/-! Field-sensitive result origins and permissions on a single receiver. -/

namespace Hirsel.CoreIR.Own.FieldBorrow

abbrev FieldPath := List UInt32

def place (path : FieldPath) : Pl := ⟨0, path.map (fun i => (0, i.toNat, 0)), false⟩

private def view : Pl := ⟨2, [], false⟩

inductive Change where
  | write
  | drop
deriving DecidableEq, Repr

def Change.act : Change → Act
  | .write => .write 0
  | .drop => .drop 0

/-- Slot 0 is the receiver, 1 another owner, 2 the returned view. Address 0
selects the changed path and address 1 reads the view. Track the destination
and, for a drop, the place whose dropped state must also be recorded. -/
def program (origin : Pl) (target : FieldPath) (op : Change) : Prog where
  slots := 3
  roots := 3
  views := []
  joins := []
  under := fun _ => []
  names := fun a => if a == 0 then [place target] else [view]
  base := fun _ => none
  sole := fun _ => false
  tracked := if op == .drop then [view, place target] else [view]
  cells := if op == .drop then [.pair view none, .pair (place target) none] else [.pair view none]
  borrows := [⟨[view], [origin]⟩]
  reads := []
  blocks := [⟨[], .other [.lend 0, op.act, .use 1] []⟩]
  owned := []
  nulls := []

theorem disjoint_write {origin : Pl} {target : FieldPath}
    (h : overlap origin (place target) = false) :
    Accepted (program origin target .write) ∧
    ∀ k, ¬ Reachable (program origin target .write) (.fault k) := by
  suffices ha : Accepted (program origin target .write) from ⟨ha, sound ha⟩
  let P := program origin target .write
  let s := applyAct P AState.init (.lend 0)
  have noSeed : P.seeds s.lend (rewrites P 0) = [] := by
    simp [Prog.seeds, rewrites, P, program, h]
  have inv : invalidate P s (rewrites P 0) = mark P s [] Bits.drops false := by
    unfold invalidate reach
    rw [noSeed]
    rfl
  refine ⟨fun _ => some AState.init, ?_⟩
  have ok : checkAct P (applyWrite P s 0) (.use 1) = true := by
    unfold applyWrite havoc
    rw [inv]
    rfl
  suffices acts : checkActs P AState.init [.lend 0, .write 0, .use 1] = true by
    change (P.wf && AState.init.le P AState.init &&
      (blockOk P AState.init ⟨[], .other [.lend 0, .write 0, .use 1] []⟩ && true && true)) = true
    simp only [blockOk, termOk, show applyInsts P AState.init [] = AState.init from rfl, acts]
    rfl
  simpa only [checkActs, checkAct, Bool.true_and, Bool.and_true, applyAct, s] using ok

private theorem mutation_dangles {origin target : FieldPath} (op : Change)
    (h : overlap (place origin) (place target) = true) (σ : Store) (onLoan : σ.loan 0 = true) :
    let P := program (place origin) target op
    ∃ σ', ActStep P σ op.act (.ok σ') ∧ σ'.st view = .dangling := by
  intro P
  let seed := fun b : Borrow => b.anchor.any fun f => overlap f (place target)
  have hits : P.seeds σ.loan seed = [view] := by
    simp [P, Prog.seeds, program, seed, onLoan, h]
  have next : P.succs σ.loan view = [] := by
    simp [P, Prog.succs, Prog.seeds, Prog.lent, program, overlap, place, view]
  have hc : closed P σ.loan seed = true := by
    unfold closed walk
    rw [show P.borrows.length = 1 from rfl, hang, hang, hits]
    simp [next]
  have hd : Dangles P σ.loan seed view :=
    ⟨view, .direct (by rw [hits]; simp), show 2 < 3 by decide, inside_self view⟩
  have denoted : Den P σ 0 (some (place target)) := List.mem_cons_self
  cases op with
  | drop =>
    have hh := hung_exec (σ := σ) (kill := inside (place target))
      (K := fun p => inside (place target) p = true) (fun _ => Iff.rfl) hc
    exact ⟨_, .drop_ok denoted rfl hh, hh.hung view (by simp [inside, place, view]) hd⟩
  | write =>
    have hh := hung_exec (σ := σ) never hc
    refine ⟨_, .write (fl := σ.flag) denoted hh (fun _ _ => rfl), ?_⟩
    have hr : P.revives (place target) view = false := by
      simp [Prog.revives, inside, place, view]
    rw [revive_st rfl, hr]
    exact hh.hung view id hd

theorem overlap_fault {origin target : FieldPath} (op : Change)
    (h : overlap (place origin) (place target) = true) :
    Reachable (program (place origin) target op) (.fault .danglingView) ∧
    ¬ Accepted (program (place origin) target op) := by
  let P := program (place origin) target op
  suffices bad : Reachable P (.fault .danglingView) from
    ⟨bad, fun ha => no_dangling_view ha bad⟩
  let σ := Store.entry P false
  let lent := { σ with loan := fun j => j == 0 || σ.loan j }
  obtain ⟨σ', step, dangling⟩ := mutation_dangles op h lent rfl
  have useView : Den P σ' 1 (some view) := List.mem_cons_self
  exact ⟨σ, entry_initial P false, .tail .refl
    (.termFault (blk := ⟨[], .other [.lend 0, op.act, .use 1] []⟩) rfl rfl rfl
      (.cons .lend (.cons step (.fault (.use_dangling useView (inside_self view) dangling)))))⟩

theorem ancestor_fault {origin target : FieldPath} (op : Change)
    (h : inside (place target) (place origin) = true) :
    Reachable (program (place origin) target op) (.fault .danglingView) ∧
    ¬ Accepted (program (place origin) target op) :=
  overlap_fault op (overlap_of_inside (inside_self _) h)

def covers (paths : List FieldPath) (p : Pl) : Bool :=
  !p.cut && paths.any fun path => inside (place path) p

def within (inner outer : List FieldPath) : Bool :=
  inner.all fun path => covers outer (place path)

private theorem lift_cover {inner outer : List FieldPath} {p : Pl}
    (sub : within inner outer = true) (h : covers inner p = true) :
    covers outer p = true := by
  simp only [within, covers, List.all_eq_true, List.any_eq_true, Bool.and_eq_true] at *
  obtain ⟨hc, path, mem, hp⟩ := h
  obtain ⟨_, parent, hm, hi⟩ := sub path mem
  exact ⟨hc, parent, hm, inside_trans hi hp⟩

private theorem within_trans {a b c : List FieldPath}
    (ab : within a b = true) (bc : within b c = true) :
    within a c = true :=
  List.all_eq_true.mpr fun p hp => lift_cover bc (List.all_eq_true.mp ab p hp)

def apart (xs ys : List FieldPath) : Bool :=
  xs.all fun x => ys.all fun y => !overlap (place x) (place y)

def prefixFree : List FieldPath → Bool
  | [] => true
  | x :: xs => apart [x] xs && prefixFree xs

def canonical (xs : List FieldPath) : Bool :=
  xs.all (fun p => !p.isEmpty) && prefixFree xs && decide (xs.Pairwise (· < ·))

structure ParamAccess where
  reads : List FieldPath
  writes : List FieldPath
deriving DecidableEq, Repr

def ParamAccess.readable (a : ParamAccess) := a.reads ++ a.writes

def ParamAccess.partialLoan (a : ParamAccess) : Bool :=
  (canonical a.reads || (a.reads == [[]] && !a.writes.isEmpty)) &&
  canonical a.writes && a.reads.all fun p => !covers a.writes (place p)

/-- A write grant also permits reads. Requiring coverage of the union and
of the writes is equivalent to checking each mode separately. -/
def ParamAccess.fits (inner outer : ParamAccess) : Bool :=
  within inner.readable outer.readable && within inner.writes outer.writes

theorem forwarding_trans {inner middle outer : ParamAccess}
    (a : inner.fits middle = true) (b : middle.fits outer = true) :
    inner.fits outer = true := by
  simp only [ParamAccess.fits, Bool.and_eq_true] at *
  exact ⟨within_trans a.1 b.1, within_trans a.2 b.2⟩

/-- An expanding recursive call may widen to a parent. Ordinary substitution
retains every field, at arbitrary finite depth. -/
theorem parent_covers (base sub : FieldPath) :
    inside (place base) (place (base ++ sub)) = true := by
  exact inside_iff.mpr ⟨rfl, (List.prefix_append base sub).map _⟩

/-- Public defaults and erased function values use the same whole surface. -/
def whole (mutable : Bool) : ParamAccess :=
  if mutable then ⟨[], [[]]⟩ else ⟨[[]], []⟩

theorem whole_surface (a : ParamAccess) (mutable : Bool) (shared : mutable = false → a.writes = []) :
    a.fits (whole mutable) = true := by
  have full : ∀ p : FieldPath, covers [[]] (place p) = true := by
    intro p
    simp [covers, inside, place]
  cases mutable <;> simp [ParamAccess.fits, within, ParamAccess.readable, whole, full, shared]

/-- One receiver and its direct place result anchors (source 0). -/
structure BorrowContract where
  access : ParamAccess
  results : List FieldPath
deriving DecidableEq, Repr

def BorrowContract.partialSignature (b : BorrowContract) (mode loan source : Nat)
    (indirect : Bool) : Bool :=
  mode == 1 && loan == 3 && source == 0 && !indirect &&
  b.access.partialLoan && canonical b.results && within b.results b.access.readable

theorem partial_not_whole {b : BorrowContract} {mode loan source : Nat} {indirect : Bool}
    (h : b.partialSignature mode loan source indirect = true) :
    mode = 1 ∧ loan = 3 ∧ source = 0 ∧ indirect = false ∧
    covers b.access.writes (place []) = false := by
  simp [BorrowContract.partialSignature, ParamAccess.partialLoan, canonical] at h
  obtain ⟨⟨⟨⟨⟨⟨hm, hl⟩, hs⟩, hi⟩, ⟨⟨_, ⟨⟨hw, _⟩, _⟩⟩, _⟩⟩, _⟩, _⟩ := h
  refine ⟨hm, hl, hs, hi, ?_⟩
  apply Bool.eq_false_iff.mpr
  intro hc
  simp only [covers, Bool.and_eq_true, List.any_eq_true] at hc
  obtain ⟨_, p, hp, inc⟩ := hc
  have := hw p hp
  simp [inside, place] at inc
  contradiction

/-- Concrete members after expansion of two named parts in one interface.
The names do not participate in forwarding between different interfaces. -/
structure Part where
  name : String
  paths : List FieldPath

structure Scope where
  shared : Part
  exclusive : Part

def Scope.access (s : Scope) : ParamAccess := ⟨s.shared.paths, s.exclusive.paths⟩

def Scope.separate (s : Scope) : Bool :=
  s.shared.name != s.exclusive.name && !s.shared.paths.isEmpty && !s.exclusive.paths.isEmpty &&
  prefixFree s.access.readable

inductive Rule where
  | groups
  | widening
  | resultOrigin
  | writeAccess
  | frozen
  | recapture
  | invalidSignature
deriving DecidableEq, Repr

/-- The returned place is a concrete witness for one declared result path.
The later call must respect the ceiling and every possible live origin. -/
structure Binding where
  allowed : Scope
  requested : ParamAccess
  results : List FieldPath
  origin : Pl
  target : FieldPath

def Binding.contract (b : Binding) : BorrowContract := ⟨b.allowed.access, b.results⟩

def Binding.check (b : Binding) : Option Rule :=
  if !b.allowed.separate then some .groups
  else if !b.contract.partialSignature 1 3 0 false then some .invalidSignature
  else if !b.requested.partialLoan then some .invalidSignature
  else if !b.requested.fits b.allowed.access then some .widening
  else if !covers b.results b.origin then some .resultOrigin
  else if !covers b.requested.writes (place b.target) then some .writeAccess
  else if !apart b.results b.requested.writes then some .frozen
  else none

def Binding.body (b : Binding) := program b.origin b.target .write

private theorem disjoint_of_apart {xs ys : List FieldPath} {x y : Pl} (sep : apart xs ys = true)
    (hx : covers xs x = true) (hy : covers ys y = true) :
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

private theorem pass_check (p : Bool) (rule : Rule) (rest : Option Rule) :
    (if !p then some rule else rest) = none ↔ p = true ∧ rest = none := by
  cases p <;> simp

def Binding.Valid (b : Binding) : Prop :=
  b.allowed.separate = true ∧ b.contract.partialSignature 1 3 0 false = true ∧
  b.requested.partialLoan = true ∧ b.requested.fits b.allowed.access = true ∧
  covers b.results b.origin = true ∧
  covers b.requested.writes (place b.target) = true ∧ apart b.results b.requested.writes = true

theorem binding_valid_iff {b : Binding} : b.check = none ↔ b.Valid := by
  rw [Binding.check, pass_check, pass_check, pass_check, pass_check, pass_check, pass_check, pass_check]
  simp [Binding.Valid]

theorem binding_sound {b : Binding} (ok : b.Valid) :
    Accepted b.body ∧ ∀ k, ¬ Reachable b.body (.fault k) := by
  obtain ⟨_, _, _, _, origin, target, freeze⟩ := ok
  exact disjoint_write (disjoint_of_apart freeze origin target)

/-- The two part labels of a public receiver whose result is anchored
to the shared part. Private path expansions are absent from this key. -/
def Scope.surface (s : Scope) := (s.shared.name, s.exclusive.name)

def Scope.concrete (s : Scope) : BorrowContract := ⟨s.access, s.shared.paths⟩

/-- A changed freeze decision invalidates a concrete premise in either
direction, including a refusal repaired by narrowing the helper. -/
theorem freeze_change {a b : BorrowContract} {live : FieldPath}
    (changed : apart [live] a.access.writes ≠ apart [live] b.access.writes) :
    a ≠ b := by
  rintro rfl
  exact changed rfl

/-- A local caller can borrow private field 2. Adding it to cursor changes
the freeze decision without changing either public part label. -/
theorem private_regroup :
    let before : Scope := ⟨⟨"data", [[0]]⟩, ⟨"cursor", [[1]]⟩⟩
    let after : Scope := { before with exclusive := ⟨"cursor", [[1], [2]]⟩ }
    before.surface = after.surface ∧ before.concrete ≠ after.concrete ∧
    apart [[2]] before.access.writes = true ∧ apart [[2]] after.access.writes = false ∧
    Accepted (program (place [2]) [1] .write) ∧
    Reachable (program (place [2]) [2] .write) (.fault .danglingView) ∧
    ¬ Accepted (program (place [2]) [2] .write) := by
  intro before after
  refine ⟨rfl, freeze_change (live := [2]) ?_, rfl, rfl, (disjoint_write rfl).1,
    overlap_fault .write rfl⟩
  exact Ne.symm Bool.false_ne_true

end Hirsel.CoreIR.Own.FieldBorrow
