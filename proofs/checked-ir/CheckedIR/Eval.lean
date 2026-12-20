import CheckedIR.Model
import CheckedIR.Validate

namespace CheckedIR

inductive FailKind where
  | division
  | overflow
  | bounds
  | unwrap
  | fail
  | assert
  | capacity
  | propagate
  deriving Repr, DecidableEq, BEq

inductive Outcome where
  | returned (values : List UInt64)
  | failed (kind : FailKind)
  | unreachable
  | unsupported (reason : String)
  | outOfFuel
  deriving Repr, DecidableEq, BEq

abbrev Env := Nat → Option UInt64

def Env.empty : Env := fun _ => none

def Env.set (env : Env) (v : Nat) (x : UInt64) : Env :=
  fun k => if k == v then some x else env k

def Env.bindMany (env : Env) : List Nat → List UInt64 → Option Env
  | [], [] => some env
  | v :: vs, x :: xs => Env.bindMany (env.set v x) vs xs
  | _, _ => none

def evalList (env : Env) : List Nat → Option (List UInt64)
  | [] => some []
  | v :: vs => do
    let x ← env v
    let xs ← evalList env vs
    some (x :: xs)

inductive StepOutcome where
  | next (env : Env)
  | branchFail (target : Nat) (kind : FailKind)
  | bad (reason : String)

def evalUnsignedBinary (op : BinaryOp) (ty : IntTy) (a b : UInt64) (fail : Option Nat) :
    Except (Option (Nat × FailKind)) UInt64 :=
  if ty.isSigned then
    .error none
  else
    let w := ty.width
    let maxVal := ty.unsignedMax
    match op with
    | .bitAnd => if fail.isNone then .ok (a &&& b) else .error none
    | .bitOr => if fail.isNone then .ok (a ||| b) else .error none
    | .bitXor => if fail.isNone then .ok (a ^^^ b) else .error none
    | .add =>
      match fail with
      | none => .error none
      | some fb =>
        let s := a.toNat + b.toNat
        if s ≤ maxVal then .ok (UInt64.ofNat s) else .error (some (fb, .overflow))
    | .sub =>
      match fail with
      | none => .error none
      | some fb =>
        if b.toNat ≤ a.toNat then .ok (UInt64.ofNat (a.toNat - b.toNat))
        else .error (some (fb, .overflow))
    | .mul =>
      match fail with
      | none => .error none
      | some fb =>
        let p := a.toNat * b.toNat
        if p ≤ maxVal then .ok (UInt64.ofNat p) else .error (some (fb, .overflow))
    | .div =>
      match fail with
      | none => .error none
      | some fb =>
        if b.toNat == 0 then .error (some (fb, .division))
        else .ok (UInt64.ofNat (a.toNat / b.toNat))
    | .rem =>
      match fail with
      | none => .error none
      | some fb =>
        if b.toNat == 0 then .error (some (fb, .division))
        else .ok (UInt64.ofNat (a.toNat % b.toNat))
    | .shl =>
      match fail with
      | none => .error none
      | some fb =>
        if b.toNat ≥ w then .error (some (fb, .overflow))
        else .ok (UInt64.ofNat ((a.toNat <<< b.toNat) % (2 ^ w)))
    | .shr =>
      match fail with
      | none => .error none
      | some fb =>
        if b.toNat ≥ w then .error (some (fb, .overflow))
        else .ok (UInt64.ofNat (a.toNat >>> b.toNat))
    | .min | .max => .error none

def evalUnsignedCompare (op : CompareOp) (ty : IntTy) (a b : UInt64) : Option UInt64 :=
  if ty.isSigned then none
  else
    let hold :=
      match op with
      | .eq => a == b
      | .ne => a != b
      | .lt => a < b
      | .le => a ≤ b
      | .gt => b < a
      | .ge => b ≤ a
    some (if hold then 1 else 0)

/-- One instruction. `frame` holds the read-only extra arguments; the frame pointer
itself stays unbound, so any use of it other than a fixed field read is unsupported. -/
def stepInst (b : Body) (frame : List UInt64) (env : Env) (inst : Inst) : StepOutcome :=
  match inst with
  | .const r bits => .next (env.set r bits)
  | .binary op ty r l x fail =>
    match env l, env x with
    | some a, some bv =>
      match evalUnsignedBinary op ty a bv fail with
      | .ok res => .next (env.set r res)
      | .error (some (fb, kind)) => .branchFail fb kind
      | .error none => .bad "unsupported binary op"
    | _, _ => .bad "undefined binary operand"
  | .compare op ty r l x =>
    match env l, env x with
    | some a, some bv =>
      match evalUnsignedCompare op ty a bv with
      | some res => .next (env.set r res)
      | none => .bad "unsupported compare op"
    | _, _ => .bad "undefined compare operand"
  | .call cid =>
    match b.calls[cid]? with
    | none => .bad "call row out of bounds"
    | some row =>
      match row.callee, row.fail with
      | .runtime _ "narrow", some fb =>
        match sliceList b.args row.args, sliceList b.pool row.results with
        | [.byValue vId, .byValue boundId], [resId] =>
          match env vId, env boundId with
          | some v, some bound =>
            if v.toNat ≤ bound.toNat then .next (env.set resId v)
            else .branchFail fb .overflow
          | _, _ => .bad "undefined narrow operand"
        | _, _ => .bad "invalid narrow call shape"
      | _, _ => .bad "unsupported call"
  | .place a none =>
    match frameField b a with
    | some k => if k < frame.length then .next env else .bad "extra-argument field beyond the frame"
    | none => .bad "unsupported address"
  | .read r a =>
    match frameField b a with
    | some k =>
      match frame[k]? with
      | some x => .next (env.set r x)
      | none => .bad "extra-argument field beyond the frame"
    | none => .bad "unsupported address"
  | _ => .bad "unsupported instruction"

def stepInsts (b : Body) (frame : List UInt64) (env : Env) : List Inst → StepOutcome
  | [] => .next env
  | inst :: rest =>
    match stepInst b frame env inst with
    | .next env' => stepInsts b frame env' rest
    | other => other

def causeKind : Cause → FailKind
  | .bounds => .bounds
  | .unwrap _ => .unwrap
  | .fail _ => .fail
  | .assert _ _ _ _ => .assert
  | .capacity _ _ => .capacity

def selectArm (val : UInt64) : List Arm → Option Nat
  | [] => none
  | arm :: rest => if arm.key == val then some arm.edge else selectArm val rest

def takeEdge (b : Body) (env : Env) (eid : Nat) : Option (Nat × Env) := do
  let e ← b.edges[eid]?
  let targetBlk ← b.blocks[e.target]?
  let argVals ← evalList env (sliceList b.pool e.args)
  let env' ← env.bindMany (sliceList b.pool targetBlk.params) argVals
  some (e.target, env')

def evalBlock (b : Body) (frame : List UInt64) : Nat → Nat → Env → Option FailKind → Outcome
  | 0, _, _, _ => .outOfFuel
  | fuel + 1, blkIdx, env, pendingFail =>
    match b.blocks[blkIdx]? with
    | none => .unsupported "block index out of bounds"
    | some blk =>
      match stepInsts b frame env (sliceList b.insts blk.insts) with
      | .bad why => .unsupported why
      | .branchFail fb kind => evalBlock b frame fuel fb env (some kind)
      | .next env' =>
        match blk.term with
        | .jump eid =>
          match takeEdge b env' eid with
          | some (target, nextEnv) => evalBlock b frame fuel target nextEnv pendingFail
          | none => .unsupported "malformed jump edge"
        | .branch cond y n =>
          match env' cond with
          | none => .unsupported "undefined branch condition"
          | some c =>
            let eid := if c != 0 then y else n
            match takeEdge b env' eid with
            | some (target, nextEnv) => evalBlock b frame fuel target nextEnv pendingFail
            | none => .unsupported "malformed branch edge"
        | .switch val ar ow =>
          match env' val with
          | none => .unsupported "undefined switch value"
          | some v =>
            let eid := (selectArm v (sliceList b.arms ar)).getD ow
            match takeEdge b env' eid with
            | some (target, nextEnv) => evalBlock b frame fuel target nextEnv pendingFail
            | none => .unsupported "malformed switch edge"
        | .raise _ (some _) => .unsupported "cleanup block unsupported"
        | .raise cause none => .failed (causeKind cause)
        | .ret vals =>
          match evalList env' (sliceList b.pool vals) with
          | some out => .returned out
          | none => .unsupported "undefined return value"
        | .propagate => .failed (pendingFail.getD .propagate)
        | .unreachable => .unreachable

/-- Runs `b` on `args`. With `extra > 0` the first five arguments bind the register
parameters and the last `extra` form the read-only frame behind the sixth. -/
def evalBody (b : Body) (fuel : Nat) (args : List UInt64) (extra : Nat := 0) : Outcome :=
  match b.blocks[0]? with
  | none => .unsupported "body has no entry block"
  | some entry =>
    let params := sliceList b.pool entry.params
    if extra = 0 then
      match Env.empty.bindMany params args with
      | none => .unsupported "entry argument count mismatch"
      | some env => evalBlock b [] fuel 0 env none
    else if entry.params.len ≠ registerParams ∨ args.length ≠ 5 + extra then
      .unsupported "entry argument count mismatch"
    else
      match Env.empty.bindMany (params.take 5) (args.take 5) with
      | none => .unsupported "entry argument count mismatch"
      | some env => evalBlock b (args.drop 5) fuel 0 env none

def evalValid (vb : ValidScalarBody) (args : List UInt64) : Outcome :=
  evalBody vb.body (vb.entryRank + 1) args vb.extra

private theorem evalUnsignedBinary_fail_eq (op : BinaryOp) (ty : IntTy) (a b : UInt64)
    (fail : Option Nat) (fb : Nat) (kind : FailKind)
    (h : evalUnsignedBinary op ty a b fail = .error (some (fb, kind))) :
    fail = some fb := by
  unfold evalUnsignedBinary at h
  split at h
  · cases h
  · cases op <;> cases fail <;> simp at h
    all_goals split at h <;> simp at h <;> exact congrArg some h.1

private theorem stepInst_branchFail_mem (b : Body) (frame : List UInt64) (env : Env) (inst : Inst) (fb : Nat) (kind : FailKind)
    (h : stepInst b frame env inst = .branchFail fb kind) : instFailTarget b inst = some fb := by
  cases inst with
  | const _ _ => simp [stepInst] at h
  | binary op ty r l x fail =>
    simp only [stepInst] at h
    cases hl : env l <;> cases hx : env x <;> simp [hl, hx] at h
    rename_i a bv
    cases hb : evalUnsignedBinary op ty a bv fail with
    | ok _ => simp [hb] at h
    | error err =>
      simp [hb] at h
      cases err with
      | none => simp at h
      | some p =>
        simp at h
        rcases h with ⟨rfl, rfl⟩
        exact evalUnsignedBinary_fail_eq op ty a bv fail p.1 p.2 hb
  | compare op ty r l x =>
    simp only [stepInst] at h
    cases hl : env l <;> cases hx : env x <;> simp [hl, hx] at h
    rename_i a bv
    cases hc : evalUnsignedCompare op ty a bv <;> simp [hc] at h
  | call cid =>
    simp only [stepInst] at h
    cases hc : b.calls[cid]? with
    | none => simp [hc] at h
    | some row =>
      simp only [hc] at h
      cases hcal : row.callee <;> cases hfail : row.fail <;> simp [hcal, hfail] at h
      rename_i r nm fb'
      by_cases hnm : nm = "narrow"
      · subst hnm
        cases hargs : sliceList b.args row.args with
          | nil => simp [hargs] at h
          | cons a1 t1 =>
            cases a1 with
            | byAddress _ => simp [hargs] at h
            | byValue v1 =>
              cases t1 with
              | nil => simp [hargs] at h
              | cons a2 t2 =>
                cases a2 with
                | byAddress _ => simp [hargs] at h
                | byValue v2 =>
                  cases t2 with
                  | cons _ _ => simp [hargs] at h
                  | nil =>
                    cases hres : sliceList b.pool row.results with
                    | nil => simp [hargs, hres] at h
                    | cons r1 rt =>
                      cases rt with
                      | cons _ _ => simp [hargs, hres] at h
                      | nil =>
                        simp only [hargs, hres] at h
                        cases hv : env v1 <;> cases hb : env v2 <;> simp [hv, hb] at h
                        split at h <;> simp at h
                        rcases h with ⟨rfl, _⟩
                        simp [instFailTarget, hc, hfail]
      · simp [hnm] at h
  | place a f =>
    cases f with
    | some _ => simp [stepInst] at h
    | none =>
      simp only [stepInst] at h
      split at h <;> (try split at h) <;> simp at h
  | read r a =>
    simp only [stepInst] at h
    split at h <;> (try split at h) <;> simp at h
  | locate _ _ => simp [stepInst] at h
  | store _ _ => simp [stepInst] at h
  | drop _ _ => simp [stepInst] at h
  | tick _ => simp [stepInst] at h

private theorem stepInsts_branchFail_mem (b : Body) (frame : List UInt64) (env : Env) (insts : List Inst) (fb : Nat) (kind : FailKind)
    (h : stepInsts b frame env insts = .branchFail fb kind) :
    ∃ inst ∈ insts, instFailTarget b inst = some fb := by
  induction insts generalizing env with
  | nil => simp [stepInsts] at h
  | cons inst rest ih =>
    simp only [stepInsts] at h
    cases hs : stepInst b frame env inst with
    | next env' =>
      simp [hs] at h
      obtain ⟨i, hi, ht⟩ := ih env' h
      exact ⟨i, List.mem_cons_of_mem _ hi, ht⟩
    | branchFail fb' k' =>
      simp [hs] at h
      rcases h with ⟨rfl, rfl⟩
      exact ⟨inst, List.mem_cons_self, stepInst_branchFail_mem b frame env inst fb' k' hs⟩
    | bad _ => simp [hs] at h

private theorem selectArm_mem (val : UInt64) (arms : List Arm) (eid : Nat)
    (h : selectArm val arms = some eid) : ∃ arm ∈ arms, arm.edge = eid := by
  induction arms with
  | nil => simp [selectArm] at h
  | cons arm rest ih =>
    simp only [selectArm] at h
    split at h
    · simp at h; exact ⟨arm, List.mem_cons_self, h⟩
    · obtain ⟨a, ha, he⟩ := ih h
      exact ⟨a, List.mem_cons_of_mem _ ha, he⟩

private theorem takeEdge_target (b : Body) (env : Env) (eid target : Nat) (env' : Env)
    (h : takeEdge b env eid = some (target, env')) :
    ∃ e, b.edges[eid]? = some e ∧ e.target = target := by
  unfold takeEdge at h
  cases he : b.edges[eid]? with
  | none => simp [he] at h
  | some e =>
    simp [he] at h
    cases hb : b.blocks[e.target]? with
    | none => simp [hb] at h
    | some blk =>
      simp [hb] at h
      cases ha : evalList env (sliceList b.pool e.args) with
      | none => simp [ha] at h
      | some avs =>
        simp [ha] at h
        cases hm : env.bindMany (sliceList b.pool blk.params) avs with
        | none => simp [hm] at h
        | some e2 =>
          simp [hm] at h
          exact ⟨e, rfl, h.1⟩

private theorem checkRanks_succ (b : Body) (ranks : List Nat) (h : checkRanks b ranks = true)
    (blkIdx : Nat) (blk : Block) (hblk : b.blocks[blkIdx]? = some blk)
    (s : Nat) (hs : s ∈ succsOfBlock b blk) :
    ranks.getD s 0 < ranks.getD blkIdx 0 := by
  unfold checkRanks at h
  simp only [Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at h
  have hzip : b.blocks.zipIdx[blkIdx]? = some (blk, blkIdx) := by
    rw [List.getElem?_zipIdx]
    simp [hblk]
  have hmem : (blk, blkIdx) ∈ b.blocks.zipIdx := List.mem_of_getElem? hzip
  exact (h.2 (blk, blkIdx) hmem s hs).2

theorem evalBlock_ne_outOfFuel (b : Body) (frame : List UInt64) (ranks : List Nat) (h : checkRanks b ranks = true) :
    ∀ fuel blkIdx env pendingFail, ranks.getD blkIdx 0 < fuel →
      evalBlock b frame fuel blkIdx env pendingFail ≠ .outOfFuel := by
  intro fuel
  induction fuel with
  | zero => intro _ _ _ hlt; omega
  | succ fuel ih =>
    intro blkIdx env pendingFail hlt
    simp only [evalBlock]
    cases hblk : b.blocks[blkIdx]? with
    | none => simp
    | some blk =>
      simp only []
      cases hsteps : stepInsts b frame env (sliceList b.insts blk.insts) with
      | bad _ => simp
      | branchFail fb kind =>
        simp only []
        obtain ⟨inst, hmem, hfail⟩ := stepInsts_branchFail_mem b frame env _ fb kind hsteps
        have hsucc : fb ∈ succsOfBlock b blk := by
          unfold succsOfBlock
          apply List.mem_append_left
          exact List.mem_flatMap.mpr ⟨inst, hmem, by simp [hfail]⟩
        have hrank := checkRanks_succ b ranks h blkIdx blk hblk fb hsucc
        exact ih fb env (some kind) (by omega)
      | next env' =>
        simp only []
        cases hterm : blk.term with
        | jump eid =>
          simp only []
          cases hte : takeEdge b env' eid with
          | none => simp
          | some p =>
            simp only []
            obtain ⟨e, he, ht⟩ := takeEdge_target b env' eid p.1 p.2 hte
            have hsucc : e.target ∈ succsOfBlock b blk := by
              unfold succsOfBlock
              apply List.mem_append_right
              simp [hterm, termTargets, he]
            have hrank := checkRanks_succ b ranks h blkIdx blk hblk e.target hsucc
            rw [← ht]
            exact ih e.target p.2 pendingFail (by omega)
        | branch cond y n =>
          simp only []
          cases hc : env' cond with
          | none => simp
          | some c =>
            simp only []
            by_cases hcz : (c != 0) = true
            · simp only [hcz, ↓reduceIte]
              cases hte : takeEdge b env' y with
              | none => simp
              | some p =>
                simp only []
                obtain ⟨e, he, ht⟩ := takeEdge_target b env' y p.1 p.2 hte
                have hsucc : e.target ∈ succsOfBlock b blk := by
                  unfold succsOfBlock
                  apply List.mem_append_right
                  simp [hterm, termTargets, he]
                have hrank := checkRanks_succ b ranks h blkIdx blk hblk e.target hsucc
                rw [← ht]
                exact ih e.target p.2 pendingFail (by omega)
            · simp only [hcz, Bool.false_eq_true, ↓reduceIte]
              cases hte : takeEdge b env' n with
              | none => simp
              | some p =>
                simp only []
                obtain ⟨e, he, ht⟩ := takeEdge_target b env' n p.1 p.2 hte
                have hsucc : e.target ∈ succsOfBlock b blk := by
                  unfold succsOfBlock
                  apply List.mem_append_right
                  simp [hterm, termTargets, he]
                have hrank := checkRanks_succ b ranks h blkIdx blk hblk e.target hsucc
                rw [← ht]
                exact ih e.target p.2 pendingFail (by omega)
        | switch val ar ow =>
          simp only []
          cases hv : env' val with
          | none => simp
          | some v =>
            simp only []
            cases hsel : selectArm v (sliceList b.arms ar) with
            | none =>
              simp only [Option.getD_none]
              cases hte : takeEdge b env' ow with
              | none => simp
              | some p =>
                simp only []
                obtain ⟨e, he, ht⟩ := takeEdge_target b env' ow p.1 p.2 hte
                have hsucc : e.target ∈ succsOfBlock b blk := by
                  unfold succsOfBlock
                  apply List.mem_append_right
                  simp [hterm, termTargets, he]
                have hrank := checkRanks_succ b ranks h blkIdx blk hblk e.target hsucc
                rw [← ht]
                exact ih e.target p.2 pendingFail (by omega)
            | some eid =>
              simp only [Option.getD_some]
              obtain ⟨arm, harm, rfl⟩ := selectArm_mem v _ eid hsel
              cases hte : takeEdge b env' arm.edge with
              | none => simp
              | some p =>
                simp only []
                obtain ⟨e, he, ht⟩ := takeEdge_target b env' arm.edge p.1 p.2 hte
                have hsucc : e.target ∈ succsOfBlock b blk := by
                  unfold succsOfBlock
                  apply List.mem_append_right
                  simp only [hterm, termTargets]
                  apply List.mem_append_left
                  exact List.mem_flatMap.mpr ⟨arm, harm, by simp [he]⟩
                have hrank := checkRanks_succ b ranks h blkIdx blk hblk e.target hsucc
                rw [← ht]
                exact ih e.target p.2 pendingFail (by omega)
        | raise cause cl =>
          cases cl <;> simp
        | ret vals =>
          simp only []
          cases evalList env' (sliceList b.pool vals) <;> simp
        | propagate => simp
        | unreachable => simp

theorem evalValid_ne_outOfFuel (vb : ValidScalarBody) (args : List UInt64) :
    evalValid vb args ≠ .outOfFuel := by
  unfold evalValid evalBody ValidScalarBody.entryRank
  cases h0 : vb.body.blocks[0]? with
  | none => simp
  | some entry =>
    simp only []
    split
    · cases hb : Env.empty.bindMany (sliceList vb.body.pool entry.params) args with
      | none => simp
      | some env =>
        simp only []
        exact evalBlock_ne_outOfFuel vb.body [] vb.ranks vb.h_ranks (vb.ranks.getD 0 0 + 1) 0 env none (by omega)
    · split
      · simp
      · cases hb : Env.empty.bindMany ((sliceList vb.body.pool entry.params).take 5) (args.take 5) with
        | none => simp
        | some env =>
          simp only []
          exact evalBlock_ne_outOfFuel vb.body (args.drop 5) vb.ranks vb.h_ranks
            (vb.ranks.getD 0 0 + 1) 0 env none (by omega)

/-- Extra fuel never changes a run that finished. -/
theorem evalBlock_fuel_mono (b : Body) (frame : List UInt64) :
    ∀ (f g blkIdx : Nat) (env : Env) (pf : Option FailKind), f ≤ g →
      evalBlock b frame f blkIdx env pf ≠ .outOfFuel →
      evalBlock b frame g blkIdx env pf = evalBlock b frame f blkIdx env pf := by
  intro f
  induction f with
  | zero => intro g blkIdx env pf _ h; simp [evalBlock] at h
  | succ f ih =>
    intro g blkIdx env pf hle h
    obtain ⟨g, rfl⟩ : ∃ g', g = g' + 1 := ⟨g - 1, by omega⟩
    have hle' : f ≤ g := by omega
    simp only [evalBlock] at h ⊢
    split <;> (try rfl)
    rename_i blk hblk
    simp only [hblk] at h
    split <;> (try rfl)
    · rename_i fb kind hs
      simp only [hs] at h
      exact ih g fb env (some kind) hle' h
    · rename_i env' hs
      simp only [hs] at h
      split <;> (try rfl)
      · rename_i eid hterm
        simp only [hterm] at h
        split <;> (try rfl)
        rename_i target nextEnv hte
        simp only [hte] at h
        exact ih g target nextEnv pf hle' h
      · rename_i cond y n hterm
        simp only [hterm] at h
        split <;> (try rfl)
        rename_i c hc
        simp only [hc] at h
        split <;> (try rfl)
        rename_i target nextEnv hte
        simp only [hte] at h
        exact ih g target nextEnv pf hle' h
      · rename_i val ar ow hterm
        simp only [hterm] at h
        split <;> (try rfl)
        rename_i v hv
        simp only [hv] at h
        split <;> (try rfl)
        rename_i target nextEnv hte
        simp only [hte] at h
        exact ih g target nextEnv pf hle' h

/-- Any fuel at or above the validated bound gives the validated run, so a proof may
evaluate at a generous fixed fuel instead of restating the body's rank. -/
theorem evalValid_eq_fuel (vb : ValidScalarBody) (args : List UInt64) (fuel : Nat)
    (hf : vb.entryRank + 1 ≤ fuel) :
    evalValid vb args = evalBody vb.body fuel args vb.extra := by
  have hne := evalValid_ne_outOfFuel vb args
  unfold evalValid evalBody at hne ⊢
  split <;> (try rfl)
  rename_i entry hentry
  simp only [hentry] at hne
  split
  · rename_i hx
    simp only [hx, ↓reduceIte] at hne
    dsimp only
    split <;> (try rfl)
    rename_i env henv
    simp only [henv] at hne
    exact (evalBlock_fuel_mono _ _ _ _ _ _ _ hf hne).symm
  · rename_i hx
    simp only [hx, ↓reduceIte] at hne
    dsimp only
    split <;> (try rfl)
    rename_i hcount
    simp only [hcount, ↓reduceIte] at hne
    split <;> (try rfl)
    rename_i env henv
    simp only [henv] at hne
    exact (evalBlock_fuel_mono _ _ _ _ _ _ _ hf hne).symm

/-- Links a kernel-decided fact about a decoded definition to its evaluation: the
validated body is `body`, it reads no frame, and its validated rank fits in `fuel`. -/
def decidedShape (body : Body) (fuel : Nat) : Except String ValidScalarBody → Bool
  | .ok x => decide (x.body = body ∧ x.extra = 0 ∧ x.entryRank + 1 ≤ fuel)
  | .error _ => false

theorem evalValid_of_decided {d : Except String ValidScalarBody} {vb : ValidScalarBody}
    (body : Body) (fuel : Nat) (hc : decidedShape body fuel d = true)
    (h : d = .ok vb) (args : List UInt64) :
    evalValid vb args = evalBody body fuel args := by
  rw [h] at hc
  obtain ⟨hb, hx, hf⟩ := of_decide_eq_true hc
  rw [evalValid_eq_fuel vb args fuel hf, hb, hx]

end CheckedIR
