import OwnSoundness.Fixture

/-!
# Source programs, the model and the shipping checker

Each case is one body over a resource `x`: an owned local, or a `view` parameter. It may read
`x`, drop it, move it to a fresh local, assign it, branch, loop, exit, fail, and view it in a
scoped anchor block. This file does three things with it.

* `lower` gives the body as a `Prog`: one act per source operation and one block per
  branch arm, loop head and join. `verdict` states what the model says: `Accepted`, which the
  kernel checks through `validate`, or a run of the machine to a fault, which the kernel
  checks through `faults`. A body for which neither is found is `open` and claims nothing.
* `rules` gives the refusal the language's ownership rules state at source level, and `output`
  gives what the program prints and whether it ends. Both are written from the rules, not
  from the checker.
* `#eval` below checks the table of `compiler/hirsel-compiler/tests/ownership_model_laws.hirsel`
  is `table`. That law runs each case through the shipping checker, lowering and an
  independent evaluator and requires the refusal or the output the table gives.

`model_refusal_is_refused` is kernel-checked over the cases: every body the model rejects,
the rules refuse. The converse does not hold. The rules refuse a move or assignment of an
anchor anywhere in the anchor's block, before any other refusal, and a loop whose body
leaves `x` in another state than at its head. The model faults
only on a later use of the view or a second drop. `table` marks those cases `strict`.

The cases are examples. They do not prove that the checker implements the rules, or that the
lowering of an arbitrary body is the `Prog` `lower` gives.
-/

namespace Hirsel.CoreIR.Own.Correspondence

open Hirsel.CoreIR.Own

/-- One source operation on `x`. `look` reads the view of the innermost anchor block. -/
inductive S where
  | read
  | drop
  | move
  | assign
  | look
  | exit
  | fail
  | branch (yes no : List S)
  | loop (body : List S)
  | anchor (body : List S)
deriving Repr

/-! ## The body in the model -/

def xp : Pl := ⟨0, [], false⟩
def vp : Pl := ⟨1, [], false⟩

def act (as : List Act) (isDrop : Bool := false) : Inst := ⟨as, none, isDrop⟩

def edge (t : Nat) : Edge := ⟨t, [], []⟩

/-- Blocks built so far; an open block is its index and its instructions. -/
abbrev Bld := List Block

def fresh (bs : Bld) : Nat × Bld := (bs.length, bs ++ [⟨[], .other [] []⟩])

def close (bs : Bld) (b : Nat) (is : List Inst) (t : Term) : Bld := bs.set b ⟨is, t⟩

def closeTo (bs : Bld) (o : Option (Nat × List Inst)) (t : Nat) : Bld :=
  match o with
  | some (b, is) => close bs b is (.other [] [edge t])
  | none => bs

mutual
def lowerSeq : List S → Option (Nat × List Inst) → Bld → Option (Nat × List Inst) × Bld
  | [], o, bs => (o, bs)
  | s :: rest, o, bs =>
    let (o', bs') := lowerOne s o bs
    lowerSeq rest o' bs'

def lowerOne : S → Option (Nat × List Inst) → Bld → Option (Nat × List Inst) × Bld
  | _, none, bs => (none, bs)
  | .read, some (b, is), bs => (some (b, is ++ [act [.use 0]]), bs)
  | .look, some (b, is), bs => (some (b, is ++ [act [.use 1]]), bs)
  | .drop, some (b, is), bs | .move, some (b, is), bs =>
    (some (b, is ++ [act [.drop 0] true]), bs)
  | .assign, some (b, is), bs => (some (b, is ++ [act [.write 0]]), bs)
  | .exit, some (b, is), bs | .fail, some (b, is), bs => (none, close bs b is (.other [] []))
  | .branch yes no, some (b, is), bs =>
    let (y, bs) := fresh bs
    let (n, bs) := fresh bs
    let bs := close bs b is (.other [] [edge y, edge n])
    let (oy, bs) := lowerSeq yes (some (y, [])) bs
    let (on, bs) := lowerSeq no (some (n, [])) bs
    match oy, on with
    | none, none => (none, bs)
    | _, _ =>
      let (j, bs) := fresh bs
      (some (j, []), closeTo (closeTo bs oy j) on j)
  | .loop body, some (b, is), bs =>
    let (h, bs) := fresh bs
    let (d, bs) := fresh bs
    let (a, bs) := fresh bs
    let bs := close (close bs b is (.other [] [edge h])) h [] (.other [] [edge d, edge a])
    let (ob, bs) := lowerSeq body (some (d, [])) bs
    (some (a, []), closeTo bs ob h)
  | .anchor body, some (b, is), bs =>
    lowerSeq body (some (b, is ++ [act [.write 1, .use 0, .lend 0]])) bs
end

/-- The body as the model's `check` sees it: `x` and the view `v` are entry places, the
borrow lends `x` to `v`, and `x` is a `view` parameter when `view`. -/
def lower (view : Bool) (ss : List S) : Prog :=
  let (o, bs) := lowerSeq ss (some (0, [])) [⟨[], .other [] []⟩]
  let bs := match o with
    | some (b, is) => close bs b is (.other [] [])
    | none => bs
  { slots := 0
    roots := 2
    views := [view, false]
    joins := []
    under := fun | 0 => [xp] | 1 => [vp] | _ => []
    names := fun | 0 => [xp] | 1 => [vp] | _ => []
    base := fun | 0 => some (0, ⟨[], false⟩) | 1 => some (1, ⟨[], false⟩) | _ => none
    sole := fun _ => false
    tracked := [xp, vp]
    cells := [.pair xp none, .pair vp none]
    borrows := [⟨[vp], [xp]⟩]
    reads := []
    blocks := bs
    owned := []
    nulls := [] }

/-! ## The model's verdict -/

def bitsNat (b : Bits) : Nat :=
  (if b.zt then 1 else 0) + (if b.zf then 2 else 0) + (if b.dt then 4 else 0) +
    (if b.df then 8 else 0)

/-- A state as a `Fixture.Row` over the body's cells, borrows and tracked places. -/
def row (P : Prog) (s : AState) : Row :=
  ⟨(List.range P.cells.length).map fun x => bitsNat (s.bits x),
    (List.range P.borrows.length).map s.lend, (List.range P.reads.length).map s.stale,
    P.tracked.map s.derived, [], []⟩

def zipOr (a b : List Bool) : List Bool := (List.range (max a.length b.length)).map fun i =>
  a.getD i false || b.getD i false

def rowJoin (a b : Row) : Row :=
  ⟨(List.range (max a.bits.length b.bits.length)).map fun i =>
      Nat.lor (a.bits.getD i 0) (b.bits.getD i 0),
    zipOr a.lend b.lend, zipOr a.stale b.stale, zipOr a.derived b.derived, [], []⟩

def send (rows : List (Option Row)) (t : Nat) (r : Row) : List (Option Row) :=
  rows.set t (some (match rows.getD t none with | some q => rowJoin q r | none => r))

/-- One round of the worklist over every block. -/
def round (P : Prog) (rows : List (Option Row)) : List (Option Row) :=
  (List.range P.blocks.length).foldl (fun rows bi =>
    match P.blocks[bi]?, rows.getD bi none with
    | some b, some r =>
      (blockOuts P (r.state P) b).foldl (fun rows ts => send rows ts.1 (row P ts.2)) rows
    | _, _ => rows) rows

/-- Start states for `validate`, by rounds until none changes. Not trusted: `validate`
checks them. -/
def solve (P : Prog) : List (Option Row) :=
  let go := fun (fuel : Nat) =>
    Nat.rec (motive := fun _ => List (Option Row))
      ((List.range P.blocks.length).map fun b => if b == 0 then some (row P AState.init) else none)
      (fun _ rows => round P rows) fuel
  go (2 * P.blocks.length + 4)

def faultsAll : List Fault := [.doubleDrop, .useAfterDrop, .viewDrop, .danglingView]

def fuel : Nat := 48

inductive Verdict where
  | accept
  | reject (k : Fault)
  | open
deriving DecidableEq, Repr

def Verdict.text : Verdict → String
  | .accept => "accept"
  | .reject .doubleDrop => "reject double drop"
  | .reject .useAfterDrop => "reject use after drop"
  | .reject .viewDrop => "reject view drop"
  | .reject .danglingView => "reject dangling view"
  | .reject _ => "reject other"
  | .open => "open"

/-- The fault `exec` reaches along the run `witness` finds. -/
def reached (P : Prog) : Option Fault :=
  match witness P faultsAll fuel with
  | some (wr, ms) => (exec P wr ms (.run 0 0 (Store.entry P wr))).faultOf
  | none => none

def verdict (view : Bool) (ss : List S) : Verdict :=
  let P := lower view ss
  if validate P (table P (solve P)) then .accept
  else match reached P with
    | some k => .reject k
    | none => .open

/-- What `verdict` claims, checked: an accepted body passes `validate` with the solved
start states, and a rejected one runs to a fault in the machine. -/
def holds (view : Bool) (ss : List S) : Bool :=
  let P := lower view ss
  match verdict view ss with
  | .accept => validate P (table P (solve P))
  | .reject _ => P.wf && faults P faultsAll fuel
  | .open => true

theorem accepted_of_holds {view : Bool} {ss : List S} (h : holds view ss = true)
    (hv : verdict view ss = .accept) : Accepted (lower view ss) := by
  unfold holds at h
  rw [hv] at h
  exact ⟨_, h⟩

theorem rejected_of_holds {view : Bool} {ss : List S} {k : Fault} (h : holds view ss = true)
    (hv : verdict view ss = .reject k) : ¬ Accepted (lower view ss) := by
  unfold holds at h
  rw [hv] at h
  simp only [Bool.and_eq_true] at h
  exact rejected_of_faults h.2

/-! ## The source rules -/

/-- Whether `x` holds its value on every path (`live`), on none (`moved`) or on some. -/
inductive X where
  | live
  | moved
  | maybe
deriving DecidableEq, Repr

def X.join : X → X → X
  | .live, .live => .live
  | .moved, .moved => .moved
  | _, _ => .maybe

def avail : X → Except String Unit
  | .live => .ok ()
  | .moved => .error "`x` was moved"
  | .maybe => .error "`x` may have been moved"

def joinOpt : Option X → Option X → Option X
  | none, b => b
  | a, none => a
  | some a, some b => some (a.join b)

mutual
/-- Whether a block moves, drops or assigns `x` inside an anchor block. -/
def changesSeq (anch : Bool) : List S → Bool
  | [] => false
  | s :: rest => changesOne anch s || changesSeq anch rest

def changesOne (anch : Bool) : S → Bool
  | .drop | .move | .assign => anch
  | .branch yes no => changesSeq anch yes || changesSeq anch no
  | .loop body => changesSeq anch body
  | .anchor body => changesSeq true body
  | _ => false
end

mutual
/-- The refusal of the move rules: a use of `x` once it may be moved, a move out of a
`view` parameter, and a loop whose body leaves `x` in another state than at its head. -/
def rulesSeq (view : Bool) : List S → Option X → Except String (Option X)
  | [], o => .ok o
  | s :: rest, o => (rulesOne view s o).bind fun o' => rulesSeq view rest o'

def rulesOne (view : Bool) : S → Option X → Except String (Option X)
  | _, none => .ok none
  | .read, some x => (avail x).map fun _ => some x
  | .look, some x => .ok (some x)
  | .drop, some x | .move, some x =>
    if view then .error "cannot move out of a view" else (avail x).map fun _ => some .moved
  | .assign, some _ => .ok (some .live)
  | .exit, some _ | .fail, some _ => .ok none
  | .branch yes no, some x =>
    (rulesSeq view yes (some x)).bind fun a =>
      (rulesSeq view no (some x)).map fun b => joinOpt a b
  | .loop body, some x =>
    (rulesSeq view body (some x)).bind fun
      | some e =>
        if e == x then .ok (some x)
        else .error "`x` is not in its loop-entry state when the loop repeats"
      | none => .ok (some x)
  | .anchor body, some x => (avail x).bind fun _ => rulesSeq view body (some x)
end

/-- The refusal of the ownership rules. A move, drop or assignment of `x` in an anchor block
is refused first, wherever it is; then the move rules in source order. -/
def rules (view : Bool) (ss : List S) : Except String Unit :=
  if changesSeq false ss then .error "`x` is viewed"
  else (rulesSeq view ss (some .live)).map fun _ => ()

/-! ## What an accepted program prints

`exercise(false)` then `exercise(true)`, each followed by `!` when it returns. `.` is a read,
`<` a move, `r` an exit and `|` the end of the body. A resource prints its tag when it is
finalized: `x` starts as `a` and the `k`-th assignment in source order gives it the `k`-th
letter from `b`. A moved value is finalized at the end of its block, after the values
declared after it; an exit or a failure finalizes every enclosing block, innermost first.
A failure ends the program. As a `view` parameter `x` is `main`'s, finalized at its end or
its failure. -/

/-- The tag of each assignment, in source order. -/
def tag (k : Nat) : Char := "bcdefghijklmnopq".toList.getD k '?'

mutual
def numberSeq : List S → Nat → List (S × Nat) × Nat
  | [], k => ([], k)
  | s :: rest, k =>
    let (n, k) := numberOne s k
    let (ns, k) := numberSeq rest k
    ((s, n) :: ns, k)

/-- The number of assignments before `s` in source order, and after it. -/
def numberOne : S → Nat → Nat × Nat
  | .assign, k => (k, k + 1)
  | .branch yes no, k => (k, (numberSeq no (numberSeq yes k).2).2)
  | .loop body, k | .anchor body, k => (k, (numberSeq body k).2)
  | _, k => (k, k)
end

inductive Out where
  | normal
  | exited
  | failed
deriving DecidableEq

structure Run where
  out : List Char
  x : Option Char
  frames : List (List Char)

def Run.emit (r : Run) (cs : List Char) : Run := { r with out := r.out ++ cs }

/-- Finalize every block, innermost first, then `x` when the body owns it. -/
def Run.unwind (view : Bool) (r : Run) : Run :=
  let r := r.emit (r.frames.flatMap List.reverse)
  let r := if view then r else r.emit r.x.toList
  { r with frames := [], x := none }

def Run.closeFrame (r : Run) : Run :=
  match r.frames with
  | f :: rest => { r.emit f.reverse with frames := rest }
  | [] => r

mutual
def runSeq (view flag : Bool) : List S → Nat → Run → Run × Out
  | [], _, r => (r, .normal)
  | s :: rest, k, r =>
    let (r, o) := runOne view flag s k r
    if o == .normal then runSeq view flag rest (numberOne s k).2 r else (r, o)

def runBlock (view flag : Bool) (body : List S) (k : Nat) (r : Run) : Run × Out :=
  let (r, o) := runSeq view flag body k { r with frames := [] :: r.frames }
  if o == .normal then (r.closeFrame, o) else (r, o)

def runOne (view flag : Bool) : S → Nat → Run → Run × Out
  | .read, _, r | .look, _, r => (r.emit ['.'], .normal)
  | .drop, _, r => ({ r.emit r.x.toList with x := none }, .normal)
  | .move, _, r =>
    let frames := match r.frames with
      | f :: rest => (f ++ r.x.toList) :: rest
      | [] => [r.x.toList]
    ({ r.emit ['<'] with x := none, frames := frames }, .normal)
  | .assign, k, r => ({ r.emit r.x.toList with x := some (tag k) }, .normal)
  | .exit, _, r => ((r.emit ['r']).unwind view, .exited)
  | .fail, _, r => (r.unwind view, .failed)
  | .branch yes no, k, r =>
    if flag then runBlock view flag yes k r else runBlock view flag no (numberSeq yes k).2 r
  | .loop body, k, r =>
    let (r, o) := runBlock view flag body k r
    if o == .normal then runBlock view flag body k r else (r, o)
  | .anchor body, k, r => runBlock view flag body k r
end

def exercise (view flag : Bool) (ss : List S) : Run × Out :=
  let (r, o) := runSeq view flag ss 0 ⟨[], some 'a', [[]]⟩
  if o == .normal then ((r.emit ['|']).unwind view, o) else (r, o)

/-- What the program prints, and whether `main` returns. -/
def output (view : Bool) (ss : List S) : String × Bool :=
  let tail := if view then ['a'] else []
  let (r1, o1) := exercise view false ss
  if o1 == .failed then (String.ofList (r1.out ++ tail), false) else
  let (r2, o2) := exercise view true ss
  if o2 == .failed then (String.ofList (r1.out ++ ['!'] ++ r2.out ++ tail), false)
  else (String.ofList (r1.out ++ ['!'] ++ r2.out ++ ['!'] ++ tail), true)

/-! ## The cases and their table -/

mutual
def codeSeq : List S → String
  | [] => ""
  | s :: rest => codeOne s ++ codeSeq rest

/-- `r d m a v x f`, `(yes|no)`, `[body]` and `{body}`. -/
def codeOne : S → String
  | .read => "r"
  | .drop => "d"
  | .move => "m"
  | .assign => "a"
  | .look => "v"
  | .exit => "x"
  | .fail => "f"
  | .branch yes no => "(" ++ codeSeq yes ++ "|" ++ codeSeq no ++ ")"
  | .loop body => "[" ++ codeSeq body ++ "]"
  | .anchor body => "{" ++ codeSeq body ++ "}"
end

/-- One line of the table: the mode (`o` an owned local, `w` a `view` parameter), the body,
what the model says, and the refusal or the output. `strict` marks a refusal of the rules
for a body the model accepts. -/
def line (view : Bool) (ss : List S) : String :=
  let model := verdict view ss
  let src := match rules view ss with
    | .error why => (if model == .accept then "strict " else "") ++ "refused " ++ why
    | .ok () =>
      let (out, ends) := output view ss
      "prints " ++ out ++ (if ends then "" else " then fails")
  (if view then "w " else "o ") ++ codeSeq ss ++ " :: " ++ model.text ++ " :: " ++ src

def atoms : List S := [.read, .drop, .move, .assign]

def owned : List (List S) :=
  let seqs := [[]] ++ atoms.map ([·]) ++ (atoms.flatMap fun a => atoms.map ([a, ·])) ++
    (atoms.flatMap fun a => atoms.flatMap fun b => atoms.map ([a, b, ·]))
  let arms : List (List S) :=
    [[], [.read], [.drop], [.move], [.assign], [.exit], [.fail], [.drop, .exit], [.drop, .assign]]
  let tails : List (List S) := [[], [.read], [.drop], [.assign]]
  let branches := arms.flatMap fun y => arms.flatMap fun n => tails.filterMap fun t =>
    let ends := fun (a : List S) => match a.getLast? with
      | some .exit | some .fail => true
      | _ => false
    if ends y && ends n && !t.isEmpty then none else some (.branch y n :: t)
  let pre : List (List S) := [[], [.drop], [.branch [.drop] []]]
  let bodies : List (List S) :=
    [[.read], [.drop], [.assign], [.drop, .assign], [.assign, .drop], [.drop, .exit],
      [.branch [.drop] [.assign]], [.branch [] [.exit]], [.branch [.drop, .exit] []],
      [.move, .assign], [.read, .drop]]
  let loops := pre.flatMap fun p => bodies.flatMap fun b => [[], [.read]].map fun t =>
    p ++ [.loop b] ++ t
  let views : List (List S) :=
    [[.look], [.read, .look], [.look, .drop], [.drop, .look], [.assign, .look],
      [.look, .assign], [.move], [.branch [.drop] [], .look], [.branch [.exit] [], .look],
      [.branch [.look] [.read]], [.loop [.look]], [.fail]]
  let anchors := pre.flatMap fun p => views.flatMap fun b => [[], [.read], [.drop]].map
    fun t => p ++ [.anchor b] ++ t
  seqs ++ branches ++ loops ++ anchors

def viewed : List (List S) :=
  let atoms : List S := [.read, .drop, .move]
  [[]] ++ atoms.map ([·]) ++ (atoms.flatMap fun a => atoms.map ([a, ·])) ++
    [[.anchor [.look]], [.anchor [.read, .look]], [.anchor [.look, .drop]],
      [.branch [.drop] []], [.branch [.read] [.exit], .read], [.loop [.read]], [.loop [.drop]],
      [.branch [.fail] [.read]]]

def cases : List (Bool × List S) := owned.map (false, ·) ++ viewed.map (true, ·)

def table : List String := cases.map fun c => line c.1 c.2

/-- Every case's verdict is checked: `Accepted` through `validate`, a fault through `faults`. -/
theorem holds_all : (cases.all fun c => holds c.1 c.2) = true := by decide +kernel

/-- Every case the model rejects, the source rules refuse. -/
theorem model_refusal_is_refused :
    (cases.all fun c => match verdict c.1 c.2, rules c.1 c.2 with
      | .reject _, .ok () => false
      | _, _ => true) = true := by decide +kernel

/-- The law file's table is `table`, line for line. -/
def lawTable (text : String) : List String :=
  let lines := text.splitOn "\n"
  let body := (lines.dropWhile fun l => !(l.startsWith "fn ownership_model_cases")).drop 1
  (body.takeWhile fun l => l.trimAscii.startsWith "#|").map fun l =>
    (l.trimAscii.toString.drop 2).toString

#eval show IO Unit from do
  let law ← IO.FS.readFile "../../compiler/hirsel-compiler/tests/ownership_model_laws.hirsel"
  let got := lawTable law
  unless got == table do
    let diff := (table.zip got).filter (fun p => p.1 != p.2) |>.take 3
    throw <| IO.userError s!"the law table differs from the model ({got.length} lines, \
      {table.length} expected); first differences: {repr diff}; expected table:\n\
      {String.intercalate "\n" table}"

end Hirsel.CoreIR.Own.Correspondence
