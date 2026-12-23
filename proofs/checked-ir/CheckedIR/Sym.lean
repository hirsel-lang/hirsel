import Lean.Elab.Tactic
import CheckedIR.Eval
import CheckedIR.ImportEvidence

/-!
Symbolic execution of a checked-IR body by reflection. `symBody` runs a body once on
symbolic arguments and returns a decision tree whose leaves are outcomes and whose
returned values are arithmetic terms over the arguments; `evalBody_eq_symBody` proves
that evaluating the tree on concrete arguments is exactly `evalBody`. A claim proof
computes the tree for its fixed body in the kernel (`sym_compute`) and is then left
with plain arithmetic over the arguments, independent of how the body is laid out.
-/

namespace CheckedIR
namespace Sym

inductive Term where
  | arg (i : Nat)
  | lit (v : UInt64)
  | bin (op : BinaryOp) (ty : IntTy) (a b : Term)
  | cmp (op : CompareOp) (a b : Term)
  deriving Repr, DecidableEq

/-- The value `evalUnsignedBinary` returns when it succeeds. -/
def binVal (op : BinaryOp) (ty : IntTy) (a b : UInt64) : UInt64 :=
  match op with
  | .bitAnd => a &&& b
  | .bitOr => a ||| b
  | .bitXor => a ^^^ b
  | .add => UInt64.ofNat (a.toNat + b.toNat)
  | .sub => UInt64.ofNat (a.toNat - b.toNat)
  | .mul => UInt64.ofNat (a.toNat * b.toNat)
  | .div => UInt64.ofNat (a.toNat / b.toNat)
  | .rem => UInt64.ofNat (a.toNat % b.toNat)
  | .shl => UInt64.ofNat ((a.toNat <<< b.toNat) % (2 ^ ty.width))
  | .shr => UInt64.ofNat (a.toNat >>> b.toNat)
  | .min | .max => 0

/-- Whether `evalUnsignedBinary` succeeds on a guarded operation. -/
def binOk (op : BinaryOp) (ty : IntTy) (a b : UInt64) : Bool :=
  match op with
  | .add => decide (a.toNat + b.toNat ≤ ty.unsignedMax)
  | .sub => decide (b.toNat ≤ a.toNat)
  | .mul => decide (a.toNat * b.toNat ≤ ty.unsignedMax)
  | .div | .rem => !(b.toNat == 0)
  | .shl | .shr => !decide (b.toNat ≥ ty.width)
  | _ => true

def cmpHold (op : CompareOp) (a b : UInt64) : Bool :=
  match op with
  | .eq => a == b
  | .ne => a != b
  | .lt => decide (a < b)
  | .le => decide (a ≤ b)
  | .gt => decide (b < a)
  | .ge => decide (b ≤ a)

def Term.eval (args : List UInt64) : Term → UInt64
  | .arg i => args.getD i 0
  | .lit v => v
  | .bin op ty a b => binVal op ty (a.eval args) (b.eval args)
  | .cmp op a b => if cmpHold op (a.eval args) (b.eval args) then 1 else 0

inductive Cond where
  | nz (t : Term)
  | ok (op : BinaryOp) (ty : IntTy) (a b : Term)
  | le (a b : Term)
  | key (t : Term) (v : UInt64)
  deriving Repr, DecidableEq

def Cond.holds (args : List UInt64) : Cond → Bool
  | .nz t => t.eval args != 0
  | .ok op ty a b => binOk op ty (a.eval args) (b.eval args)
  | .le a b => decide ((a.eval args).toNat ≤ (b.eval args).toNat)
  | .key t v => v == t.eval args

inductive Tree where
  | out (o : Outcome)
  | ret (vals : List Term)
  | ite (c : Cond) (yes no : Tree)
  deriving Repr, DecidableEq

def Tree.denote (args : List UInt64) : Tree → Outcome
  | .out o => o
  | .ret ts => .returned (ts.map (Term.eval args))
  | .ite c t e => if c.holds args then t.denote args else e.denote args

abbrev SEnv := Nat → Option Term

def SEnv.empty : SEnv := fun _ => none

def SEnv.set (s : SEnv) (v : Nat) (t : Term) : SEnv :=
  fun k => if k == v then some t else s k

def SEnv.bindMany (s : SEnv) : List Nat → List Term → Option SEnv
  | [], [] => some s
  | v :: vs, t :: ts => SEnv.bindMany (s.set v t) vs ts
  | _, _ => none

def symList (s : SEnv) : List Nat → Option (List Term)
  | [] => some []
  | v :: vs => do
    let t ← s v
    let ts ← symList s vs
    some (t :: ts)

def SEnv.denote (args : List UInt64) (s : SEnv) : Env :=
  fun r => (s r).map (Term.eval args)

inductive SStep where
  | next (s : SEnv)
  | require (c : Cond) (s : SEnv)
  | guard (c : Cond) (s : SEnv) (target : Nat) (kind : FailKind)
  | bad (reason : String)

def SStep.denote (args : List UInt64) : SStep → StepOutcome
  | .next s => .next (s.denote args)
  | .require c s => if c.holds args then .next (s.denote args) else .bad "unsupported binary op"
  | .guard c s fb kind => if c.holds args then .next (s.denote args) else .branchFail fb kind
  | .bad why => .bad why

def symBinary (s : SEnv) (op : BinaryOp) (ty : IntTy) (r : Nat) (a b : Term) (fail : Option Nat) : SStep :=
  if ty.isSigned then .bad "unsupported binary op" else
  match op, fail with
  | .bitAnd, none | .bitOr, none | .bitXor, none => .next (s.set r (.bin op ty a b))
  | .shl, none | .shr, none => .require (.ok op ty a b) (s.set r (.bin op ty a b))
  | .add, some fb | .sub, some fb | .mul, some fb | .shl, some fb | .shr, some fb =>
    .guard (.ok op ty a b) (s.set r (.bin op ty a b)) fb .overflow
  | .div, some fb | .rem, some fb => .guard (.ok op ty a b) (s.set r (.bin op ty a b)) fb .division
  | _, _ => .bad "unsupported binary op"

def symInst (b : Body) (nf : Nat) (s : SEnv) : Inst → SStep
  | .const r bits => .next (s.set r (.lit bits))
  | .binary op ty r l x fail =>
    match s l, s x with
    | some a, some c => symBinary s op ty r a c fail
    | _, _ => .bad "undefined binary operand"
  | .compare op ty r l x =>
    match s l, s x with
    | some a, some c => if ty.isSigned then .bad "unsupported compare op" else .next (s.set r (.cmp op a c))
    | _, _ => .bad "undefined compare operand"
  | .call cid =>
    match b.calls[cid]? with
    | none => .bad "call row out of bounds"
    | some row =>
      match row.callee, row.fail with
      | .runtime _ "narrow", some fb =>
        match sliceList b.args row.args, sliceList b.pool row.results with
        | [.byValue vId, .byValue boundId], [resId] =>
          match s vId, s boundId with
          | some v, some bound => .guard (.le v bound) (s.set resId v) fb .overflow
          | _, _ => .bad "undefined narrow operand"
        | _, _ => .bad "invalid narrow call shape"
      | _, _ => .bad "unsupported call"
  | .place a none =>
    match frameField b a with
    | some k => if k < nf then .next s else .bad "extra-argument field beyond the frame"
    | none => .bad "unsupported address"
  | .read r a =>
    match frameField b a with
    | some k => if k < nf then .next (s.set r (.arg (5 + k))) else .bad "extra-argument field beyond the frame"
    | none => .bad "unsupported address"
  | _ => .bad "unsupported instruction"

def symInsts (b : Body) (nf : Nat) (k : SEnv → Tree) (kf : Nat → FailKind → Tree) :
    SEnv → List Inst → Tree
  | s, [] => k s
  | s, inst :: rest =>
    match symInst b nf s inst with
    | .next s' => symInsts b nf k kf s' rest
    | .require c s' => .ite c (symInsts b nf k kf s' rest) (.out (.unsupported "unsupported binary op"))
    | .guard c s' fb kind => .ite c (symInsts b nf k kf s' rest) (kf fb kind)
    | .bad why => .out (.unsupported why)

def symTakeEdge (b : Body) (s : SEnv) (eid : Nat) : Option (Nat × SEnv) := do
  let e ← b.edges[eid]?
  let targetBlk ← b.blocks[e.target]?
  let ts ← symList s (sliceList b.pool e.args)
  let s' ← s.bindMany (sliceList b.pool targetBlk.params) ts
  some (e.target, s')

def symSwitch (go : Nat → Tree) (t : Term) (ow : Nat) : List Arm → Tree
  | [] => go ow
  | arm :: rest => .ite (.key t arm.key) (go arm.edge) (symSwitch go t ow rest)

def symTerm (b : Body) (rec : Nat → SEnv → Tree) (term : Terminator) (pf : Option FailKind)
    (s' : SEnv) : Tree :=
  let go := fun (why : String) (eid : Nat) =>
    match symTakeEdge b s' eid with
    | some (target, ns) => rec target ns
    | none => Tree.out (.unsupported why)
  match term with
  | .jump eid => go "malformed jump edge" eid
  | .branch cond y n =>
    match s' cond with
    | none => .out (.unsupported "undefined branch condition")
    | some c => .ite (.nz c) (go "malformed branch edge" y) (go "malformed branch edge" n)
  | .switch val ar ow =>
    match s' val with
    | none => .out (.unsupported "undefined switch value")
    | some v => symSwitch (go "malformed switch edge") v ow (sliceList b.arms ar)
  | .raise _ (some _) => .out (.unsupported "cleanup block unsupported")
  | .raise cause none => .out (.failed (causeKind cause))
  | .ret vals =>
    match symList s' (sliceList b.pool vals) with
    | some ts => .ret ts
    | none => .out (.unsupported "undefined return value")
  | .propagate => .out (.failed (pf.getD .propagate))
  | .unreachable => .out .unreachable

def symBlock (b : Body) (nf : Nat) : Nat → Nat → SEnv → Option FailKind → Tree
  | 0, _, _, _ => .out .outOfFuel
  | fuel + 1, blkIdx, s, pf =>
    match b.blocks[blkIdx]? with
    | none => .out (.unsupported "block index out of bounds")
    | some blk =>
      symInsts b nf (symTerm b (fun t ns => symBlock b nf fuel t ns pf) blk.term pf)
        (fun fb kind => symBlock b nf fuel fb s (some kind)) s (sliceList b.insts blk.insts)

def argTerms (n : Nat) : List Term := (List.range n).map Term.arg

def symBody (b : Body) (fuel nargs extra : Nat) : Tree :=
  match b.blocks[0]? with
  | none => .out (.unsupported "body has no entry block")
  | some entry =>
    let params := sliceList b.pool entry.params
    if extra = 0 then
      match SEnv.empty.bindMany params (argTerms nargs) with
      | none => .out (.unsupported "entry argument count mismatch")
      | some s => symBlock b 0 fuel 0 s none
    else if entry.params.len ≠ registerParams ∨ nargs ≠ 5 + extra then
      .out (.unsupported "entry argument count mismatch")
    else
      match SEnv.empty.bindMany (params.take 5) (argTerms 5) with
      | none => .out (.unsupported "entry argument count mismatch")
      | some s => symBlock b extra fuel 0 s none

/-! ## Soundness -/

section Soundness
variable (args : List UInt64)

theorem denote_set (s : SEnv) (v : Nat) (t : Term) :
    (s.set v t).denote args = (s.denote args).set v (t.eval args) := by
  funext k
  simp only [SEnv.denote, SEnv.set, Env.set]
  split <;> rfl

theorem denote_apply (s : SEnv) (r : Nat) : s.denote args r = (s r).map (Term.eval args) := rfl

theorem bindMany_denote (s : SEnv) (vs : List Nat) (ts : List Term) :
    (s.denote args).bindMany vs (ts.map (Term.eval args)) =
      (s.bindMany vs ts).map (SEnv.denote args) := by
  induction vs generalizing s ts with
  | nil => cases ts <;> rfl
  | cons v vs ih =>
    cases ts with
    | nil => rfl
    | cons t ts =>
      simp only [List.map_cons, Env.bindMany, SEnv.bindMany]
      rw [← denote_set, ih]

theorem evalList_denote (s : SEnv) (vs : List Nat) :
    evalList (s.denote args) vs = (symList s vs).map (List.map (Term.eval args)) := by
  induction vs with
  | nil => rfl
  | cons v vs ih =>
    simp only [evalList, symList, ih, SEnv.denote]
    cases s v <;> cases symList s vs <;> rfl

theorem takeEdge_denote (b : Body) (s : SEnv) (eid : Nat) :
    takeEdge b (s.denote args) eid =
      (symTakeEdge b s eid).map (fun p => (p.1, p.2.denote args)) := by
  simp only [takeEdge, symTakeEdge, Option.bind_eq_bind]
  cases b.edges[eid]? with
  | none => rfl
  | some e =>
    simp only [Option.bind_some]
    cases b.blocks[e.target]? with
    | none => rfl
    | some blk =>
      simp only [Option.bind_some, evalList_denote]
      cases symList s (sliceList b.pool e.args) with
      | none => rfl
      | some ts =>
        simp only [Option.map_some, Option.bind_some, bindMany_denote]
        cases s.bindMany (sliceList b.pool blk.params) ts <;> rfl

theorem stepInst_denote (b : Body) (frame : List UInt64) (s : SEnv) (inst : Inst)
    (hframe : ∀ k, k < frame.length → frame[k]? = some (args.getD (5 + k) 0)) :
    stepInst b frame (s.denote args) inst = (symInst b frame.length s inst).denote args := by
  cases inst with
  | const r bits => simp [stepInst, symInst, SStep.denote, denote_set, Term.eval]
  | binary op ty r l x fail =>
    simp only [stepInst, symInst, SEnv.denote]
    cases s l <;> cases s x <;> simp only [Option.map_none, Option.map_some, SStep.denote]
    rename_i a c
    unfold symBinary evalUnsignedBinary
    by_cases hs : ty.isSigned
    · simp [hs]
    · simp only [hs, Bool.false_eq_true, ↓reduceIte]
      cases op <;> cases fail <;>
        simp [Cond.holds, binOk, binVal, denote_set, Term.eval] <;>
        split <;> (rename_i heq; split at heq) <;> simp_all
  | compare op ty r l x =>
    simp only [stepInst, symInst, denote_apply]
    cases s l <;> cases s x <;> simp only [Option.map_none, Option.map_some, SStep.denote]
    rename_i a c
    unfold evalUnsignedCompare
    by_cases hs : ty.isSigned
    · simp [hs]
    · simp only [hs, Bool.false_eq_true, ↓reduceIte, denote_set]
      simp only [Term.eval, cmpHold]
      cases op <;> rfl
  | call cid =>
    simp only [stepInst, symInst]
    cases b.calls[cid]? with
    | none => rfl
    | some row =>
      simp only
      cases hc : row.callee <;> cases hf : row.fail <;> try rfl
      case runtime.none rg nm =>
        by_cases hnm : nm = "narrow" <;> simp [hnm, SStep.denote]
      case runtime.some rg nm fb =>
      by_cases hnm : nm = "narrow"
      · subst hnm
        cases hargs : sliceList b.args row.args with
        | nil => rfl
        | cons a1 t1 =>
          cases a1 with
          | byAddress _ => rfl
          | byValue v1 =>
            cases t1 with
            | nil => rfl
            | cons a2 t2 =>
              cases a2 with
              | byAddress _ => rfl
              | byValue v2 =>
                cases t2 with
                | cons _ _ => rfl
                | nil =>
                  cases hres : sliceList b.pool row.results with
                  | nil => rfl
                  | cons r1 rt =>
                    cases rt with
                    | cons _ _ => rfl
                    | nil =>
                      simp only [denote_apply]
                      cases s v1 <;> cases s v2 <;>
                        simp [SStep.denote, Cond.holds, denote_set]
      · simp [hnm, SStep.denote]
  | place a f =>
    cases f with
    | some _ => rfl
    | none =>
      simp only [stepInst, symInst]
      cases frameField b a with
      | none => rfl
      | some k => by_cases hk : k < frame.length <;> simp [hk, SStep.denote]
  | read r a =>
    simp only [stepInst, symInst]
    cases frameField b a with
    | none => rfl
    | some k =>
      by_cases hk : k < frame.length
      · simp only [hk, ↓reduceIte, hframe k hk, SStep.denote, denote_set, Term.eval]
      · have : frame[k]? = none := List.getElem?_eq_none (by omega)
        simp [hk, SStep.denote]
  | locate _ _ => rfl
  | store _ _ => rfl
  | drop _ _ => rfl
  | tick _ => rfl

theorem stepInsts_cases (b : Body) (frame : List UInt64)
    (hframe : ∀ k, k < frame.length → frame[k]? = some (args.getD (5 + k) 0))
    (k : SEnv → Tree) (kf : Nat → FailKind → Tree) (insts : List Inst) (s : SEnv) :
    (∃ s', stepInsts b frame (s.denote args) insts = .next (s'.denote args) ∧
        (symInsts b frame.length k kf s insts).denote args = (k s').denote args) ∨
    (∃ fb kind, stepInsts b frame (s.denote args) insts = .branchFail fb kind ∧
        (symInsts b frame.length k kf s insts).denote args = (kf fb kind).denote args) ∨
    (∃ why, stepInsts b frame (s.denote args) insts = .bad why ∧
        (symInsts b frame.length k kf s insts).denote args = .unsupported why) := by
  induction insts generalizing s with
  | nil => exact .inl ⟨s, rfl, rfl⟩
  | cons inst rest ih =>
    simp only [stepInsts, symInsts, stepInst_denote args b frame s inst hframe]
    cases symInst b frame.length s inst with
    | next s' => exact ih s'
    | require c s' =>
      by_cases h : c.holds args = true
      · simp only [SStep.denote, Tree.denote, h, ↓reduceIte]
        exact ih s'
      · simp only [SStep.denote, Tree.denote, h, ↓reduceIte, Bool.false_eq_true]
        exact .inr (.inr ⟨_, rfl, rfl⟩)
    | guard c s' fb kind =>
      by_cases h : c.holds args = true
      · simp only [SStep.denote, Tree.denote, h, ↓reduceIte]
        exact ih s'
      · simp only [SStep.denote, Tree.denote, h, ↓reduceIte, Bool.false_eq_true]
        exact .inr (.inl ⟨fb, kind, rfl, rfl⟩)
    | bad why => exact .inr (.inr ⟨why, rfl, rfl⟩)

theorem symSwitch_denote (G : Nat → Outcome) (go : Nat → Tree)
    (hgo : ∀ eid, G eid = (go eid).denote args) (t : Term) (ow : Nat) (arms : List Arm) :
    G ((selectArm (t.eval args) arms).getD ow) = (symSwitch go t ow arms).denote args := by
  induction arms with
  | nil => exact hgo ow
  | cons arm rest ih =>
    simp only [selectArm, symSwitch, Tree.denote, Cond.holds]
    by_cases h : (arm.key == Term.eval args t) = true <;> simp only [h, ↓reduceIte, Option.getD_some] <;>
      first | exact hgo arm.edge | exact ih

theorem evalBlock_denote (b : Body) (frame : List UInt64)
    (hframe : ∀ k, k < frame.length → frame[k]? = some (args.getD (5 + k) 0)) :
    ∀ fuel blk (s : SEnv) pf,
      evalBlock b frame fuel blk (s.denote args) pf = (symBlock b frame.length fuel blk s pf).denote args := by
  intro fuel
  induction fuel with
  | zero => intro _ _ _; rfl
  | succ fuel ih =>
    intro blk s pf
    simp only [evalBlock, symBlock]
    cases b.blocks[blk]? with
    | none => rfl
    | some blkv =>
      simp only
      rcases stepInsts_cases args b frame hframe
          (symTerm b (fun t ns => symBlock b frame.length fuel t ns pf) blkv.term pf)
          (fun fb kind => symBlock b frame.length fuel fb s (some kind))
          (sliceList b.insts blkv.insts) s with
        ⟨s', hst, htr⟩ | ⟨fb, kind, hst, htr⟩ | ⟨why, hst, htr⟩
      · rw [hst, htr]
        simp only
        have hgo : ∀ why eid,
            (match takeEdge b (s'.denote args) eid with
              | some (target, nextEnv) => evalBlock b frame fuel target nextEnv pf
              | none => Outcome.unsupported why) =
            (match symTakeEdge b s' eid with
              | some (target, ns) => symBlock b frame.length fuel target ns pf
              | none => Tree.out (.unsupported why)).denote args := by
          intro why eid
          rw [takeEdge_denote]
          cases symTakeEdge b s' eid with
          | none => rfl
          | some p => exact ih p.1 p.2 pf
        unfold symTerm
        cases blkv.term with
        | jump eid => exact hgo _ eid
        | branch cond y n =>
          simp only [denote_apply]
          cases s' cond with
          | none => rfl
          | some c =>
            simp only [Option.map_some, Tree.denote, Cond.holds]
            by_cases h : (Term.eval args c != 0) = true <;> simp only [h, ↓reduceIte] <;>
              first | exact hgo _ y | exact hgo _ n
        | switch val ar ow =>
          simp only [denote_apply]
          cases s' val with
          | none => rfl
          | some v =>
            simp only [Option.map_some]
            exact symSwitch_denote args _ _ (hgo "malformed switch edge") v ow _
        | raise cause cl => cases cl <;> rfl
        | ret vals =>
          simp only [evalList_denote]
          cases symList s' (sliceList b.pool vals) <;> rfl
        | propagate => rfl
        | unreachable => rfl
      · rw [hst, htr]
        exact ih fb s (some kind)
      · rw [hst, htr]


theorem argTerms_eval (n : Nat) (h : n ≤ args.length) :
    (argTerms n).map (Term.eval args) = args.take n := by
  apply List.ext_getElem
  · simp [argTerms]; omega
  · intro i h1 h2
    simp [argTerms, Term.eval, List.getD]
    rw [List.getElem?_eq_getElem (by simp at h2; omega)]
    rfl

theorem evalBody_eq_symBody (b : Body) (fuel extra : Nat) :
    evalBody b fuel args extra = (symBody b fuel args.length extra).denote args := by
  simp only [evalBody, symBody]
  cases b.blocks[0]? with
  | none => rfl
  | some entry =>
    simp only
    by_cases hx : extra = 0
    · simp only [hx, ↓reduceIte]
      have hempty : Env.empty = SEnv.empty.denote args := rfl
      have hargs : args = (argTerms args.length).map (Term.eval args) := by
        rw [argTerms_eval args _ (Nat.le_refl _), List.take_length]
      have h := bindMany_denote args SEnv.empty (sliceList b.pool entry.params) (argTerms args.length)
      rw [← hargs] at h
      rw [hempty, h]
      cases SEnv.empty.bindMany (sliceList b.pool entry.params) (argTerms args.length) with
      | none => rfl
      | some s =>
        simp only [Option.map_some]
        exact evalBlock_denote args b [] (by intro k hk; simp at hk) fuel 0 s none
    · simp only [hx, ↓reduceIte]
      split
      · rfl
      · rename_i hcount
        have hlen : args.length = 5 + extra := by omega
        have hempty : Env.empty = SEnv.empty.denote args := rfl
        have hargs : args.take 5 = (argTerms 5).map (Term.eval args) := by
          rw [argTerms_eval args _ (by omega)]
        rw [hempty, hargs, bindMany_denote]
        cases SEnv.empty.bindMany ((sliceList b.pool entry.params).take 5) (argTerms 5) with
        | none => rfl
        | some s =>
          simp only [Option.map_some]
          have hfl : (args.drop 5).length = extra := by simp; omega
          have := evalBlock_denote args b (args.drop 5) (by
            intro k hk
            simp only [List.getElem?_drop, List.getD]
            rw [List.getElem?_eq_getElem (by simp at hk; omega)]
            rfl) fuel 0 s none
          rw [hfl] at this
          exact this

end Soundness

/-! ## Computing the tree of a fixed body -/

open Lean Meta in
/-- The closed value `e` as a literal-only term: kernel reduction to a constructor, applied
to every field; `Nat` and `UInt64` fields become numerals. Only proposes a term; the
equation it enters is proved by `decide +kernel`. -/
def kernelNormalize : Nat → Expr → MetaM Expr
  | 0, _ => throwError "sym_compute: term too deep"
  | fuel + 1, e => do
    let env ← getEnv
    let natOf (x : Expr) : MetaM Nat := do
      match ← ofExceptKernelException (Kernel.whnf env {} x) with
      | .lit (.natVal n) => pure n
      | r => throwError "sym_compute: not a numeral: {r}"
    let ty ← whnfR (← inferType e)
    if ty.isConstOf ``Nat then
      return mkNatLit (← natOf e)
    if ty.isConstOf ``UInt64 then
      return toExpr (UInt64.ofNat (← natOf (mkApp (mkConst ``UInt64.toNat) e)))
    let r ← ofExceptKernelException (Kernel.whnf env {} e)
    if let .lit (.strVal _) := r then return r
    let .const c _ := r.getAppFn
      | throwError "sym_compute: no constructor at {r}"
    let some (.ctorInfo ci) := env.find? c
      | throwError "sym_compute: {c} is not a constructor"
    let args := r.getAppArgs
    let mut out := args.extract 0 ci.numParams
    for a in args.extract ci.numParams args.size do
      out := out.push (← kernelNormalize fuel a)
    return mkAppN r.getAppFn out

open Lean Meta Elab Tactic in
/-- Replaces the first `symBody b fuel nargs extra` with closed arguments in the goal by the
tree it computes, proved equal by kernel evaluation. -/
elab "sym_compute" : tactic => withMainContext do
  let goal ← instantiateMVars (← getMainTarget)
  let some e := goal.find? (fun e => e.isAppOfArity ``symBody 4 && !e.hasFVar && !e.hasMVar)
    | throwError "sym_compute: no closed `symBody` application in the goal"
  let lit ← kernelNormalize 10000 e
  let lhs ← Term.exprToSyntax e
  let rhs ← Term.exprToSyntax lit
  evalTactic (← `(tactic| rw [show $lhs = $rhs by decide +kernel]))

end Sym
end CheckedIR
