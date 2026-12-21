import Lean
import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval
import CheckedIR.ImportEvidence
import CheckedIR.Sym
import CheckedIR.SymArith
import CheckedIR.Witness
import CheckedIR.AxiomAudit

/-!
Generic loader, symbolic prover and witness checker for independent executable properties.

An independent executable property binds a placed subject function `S : params → result`
in `CheckedIR.EvidenceData.bundle` to a separately compiled pure boolean predicate
`R : params ++ [result] → bool` in `CheckedIR.RuleData.bundle`.

The proof obligations stay stated using only constants already pinned in the shared
`CheckedIR.TypedClaim` export, so any non-compiler package can prove and offline-recheck
new properties without modifying the shared base or rebuilding the verifier.
-/

namespace CheckedIR
namespace ExecutableProperty

open Lean Elab Command Meta Tactic

private def addAbbrev (declName : Name) (ty val : Expr) : CommandElabM Unit := do
  liftTermElabM do
    let decl := Declaration.defnDecl {
      name := declName
      levelParams := []
      type := ty
      value := val
      hints := ReducibilityHints.abbrev
      safety := DefinitionSafety.safe
    }
    addAndCompile decl

/-- Loads an independently compiled `hirsel.evidence.v2` rule bundle into `bundle` in the
current namespace (typically `CheckedIR.RuleData`), checking its format, backend, build
mode, and that it exports a single definition matching `selector` and `bodySha`. -/
elab "load_checked_rule " path:str selector:str bodySha:str : command => do
  let fileName := (← getFileName)
  let baseDir := System.FilePath.parent fileName |>.getD "."
  let fullPath := baseDir / path.getString
  let raw ← IO.FS.readFile fullPath
  let bundle ←
    match Decode.decodeEvidence raw with
    | .ok b => pure b
    | .error e => throwError "failed to decode rule evidence JSON `{fullPath}`: {e}"
  if bundle.format != "hirsel.evidence.v2" then
    throwError "unexpected rule evidence format `{bundle.format}`"
  if bundle.backend != "direct" then
    throwError "unexpected rule evidence backend `{bundle.backend}`"
  if bundle.build.mode != "standalone" then
    throwError "unexpected rule build mode `{bundle.build.mode}`"
  let wantSel := selector.getString
  let wantSha := bodySha.getString
  match bundle.definitions with
  | [d] =>
    if d.selector != wantSel then
      throwError "rule selector `{d.selector}` != expected `{wantSel}`"
    if d.bodySha256 != wantSha then
      throwError "rule body_sha256 `{d.bodySha256}` != expected `{wantSha}`"
  | _ =>
    throwError "rule bundle must contain exactly one definition"
  let ns ← getCurrNamespace
  addAbbrev (ns ++ `bundle) (mkConst ``EvidenceBundle) (toExpr bundle)

theorem evalValid_eq_sym (vb : ValidScalarBody) (fuel : Nat) (args : List UInt64)
    (hfuel : vb.entryRank + 1 ≤ fuel) :
    evalValid vb args = (Sym.symBody vb.body fuel args.length vb.extra).denote args := by
  rw [evalValid_eq_fuel vb args fuel hfuel, Sym.evalBody_eq_symBody]

/-- Unpacks `findDefinition b sel = .ok ev` and `validateDefinition ev sel params res = .ok vb`
for a closed bundle `b`, returning `ev`, `vb`, and the normalized body/extra/fuel facts. -/
theorem decode_valid_ok {b : EvidenceBundle} {sel : String} {params : List String} {res : String}
    {ev : DefinitionEvidence} {vb : ValidScalarBody}
    (h1 : Decode.findDefinition b sel = .ok ev)
    (h2 : validateDefinition ev sel params res = .ok vb) :
    Decode.findDefinition b sel = .ok ev ∧
    validateDefinition ev sel params res = .ok vb :=
  ⟨h1, h2⟩

/-- Normalizes a closed `evalValid vb args` application in the goal to a literal `Tree.denote`
using `evalValid_eq_sym` and `sym_compute`. -/
theorem evalValid_of_shape {vb : ValidScalarBody} {body : Body} {extra fuel : Nat}
    (hb : vb.body = body) (hx : vb.extra = extra) (hf : vb.entryRank + 1 ≤ fuel)
    (args : List UInt64) :
    evalValid vb args = (Sym.symBody body fuel args.length extra).denote args := by
  rw [evalValid_eq_sym vb fuel args hf, hb, hx]

/-- Replaces the first closed `Sym.symBody` application inside local hypothesis `h` with
its kernel-normalized decision tree literal, proved equal by `decide +kernel` once. -/
elab "sym_rewrite " h:ident : tactic => withMainContext do
  let fvar ← getFVarFromUserName h.getId
  let ty ← instantiateMVars (← inferType fvar)
  let some e := ty.find? (fun e => e.isAppOfArity ``Sym.symBody 4 && !e.hasFVar && !e.hasMVar)
    | throwError "sym_rewrite: no closed `Sym.symBody` application in `{h}`"
  let lit ← Sym.kernelNormalize 10000 e
  let lhs ← Term.exprToSyntax e
  let rhs ← Term.exprToSyntax lit
  evalTactic (← `(tactic| (
    have hSymTreeEq : $lhs = $rhs := by decide +kernel
    rw [hSymTreeEq] at $h:ident
    clear hSymTreeEq)))

/-- Closes a single symbolic leaf for rule totality:
either the path is unreachable (`False`), or the tree returns `.returned [v]` with `v = 0 ∨ v = 1`. -/
macro "prop_total_leaf" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  first
    | (refine ⟨0, ?_, Or.inl rfl⟩; sym_leaf)
    | (refine ⟨1, ?_, Or.inr rfl⟩; sym_leaf)
    | (exfalso; sym_leaf)
    | (simp only [Outcome.returned.injEq, List.cons.injEq, and_true] at *;
       first
         | (refine ⟨0, by sym_leaf, Or.inl rfl⟩)
         | (refine ⟨1, by sym_leaf, Or.inr rfl⟩)
         | (exfalso; sym_leaf))))

/-- Evaluates a `Tree.denote` expression in the goal, splits all branches, and discharges
every leaf of a rule-totality goal `∃ b, tree.denote args = .returned [b] ∧ (b = 0 ∨ b = 1)`. -/
macro "prop_close_total" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  simp only [Sym.Tree.denote, Sym.Cond.holds, Sym.Term.eval, Sym.binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  try simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  try simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Bool.false_eq_true, Bool.true_eq_false, not_false_eq_true, not_true_eq_false, eq_self, ↓reduceIte,
    Sym.decide_any_eq_true, Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, ne_eq, UInt64.reduceToNat] at *
  repeat' sym_split
  all_goals prop_total_leaf))

/-- Given `∃ res, lhs = .returned [res] ∧ rest` in the goal, inspects `lhs` only:
if `lhs` is `.returned [v]` with no loose bvars, instantiates `res := v` and leaves `rest[v]`;
otherwise discharges the unreachable branch via `exfalso; sym_leaf`. -/
elab "prop_instantiate_leaf" : tactic => withMainContext do
  let goal ← instantiateMVars (← getMainTarget)
  let goal := goal.consumeMData
  if goal.isAppOfArity ``Exists 2 then
    if let .lam _ _ body _ := (goal.getArg! 1).consumeMData then
      let body := body.consumeMData
      if body.isAppOfArity ``And 2 then
        let firstEq := (body.getArg! 0).consumeMData
        if firstEq.isAppOfArity ``Eq 3 then
          let lhs := (firstEq.getArg! 1).consumeMData
          if lhs.isAppOfArity ``Outcome.returned 1 then
            let listExpr := (lhs.getArg! 0).consumeMData
            if listExpr.isAppOfArity ``List.cons 3 then
              let valExpr := listExpr.getArg! 1
              if !valExpr.hasLooseBVars then
                let valStx ← Term.exprToSyntax valExpr
                evalTactic (← `(tactic| refine ⟨$valStx, rfl, ?_⟩))
                return
  throwError "prop_instantiate_leaf: could not extract returned value from {goal}"

/-- Closes `ruleTree.denote ... = .returned [1]` after `res` has been instantiated. -/
macro "prop_close_rule_leaf" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  simp only [Sym.Tree.denote, Sym.Cond.holds, Sym.Term.eval, Sym.binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  try simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  try simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Bool.false_eq_true, Bool.true_eq_false, not_false_eq_true, not_true_eq_false, eq_self, ↓reduceIte,
    Sym.decide_any_eq_true, Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, ne_eq, UInt64.reduceToNat] at *
  repeat' sym_split
  all_goals sym_leaf))

/-- Closes a single leaf of `∃ res, evalS = .returned [res] ∧ [dom(res) ∧] evalValid vbR ... = .returned [1]`
using precomputed rule hypothesis `h`. -/
macro "prop_subject_leaf " h:ident : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  first
    | (exfalso; sym_leaf)
    | (prop_instantiate_leaf;
       first
         | (constructor; (sym_leaf); (rw [$h:ident] <;> first | rfl | prop_close_rule_leaf))
         | (rw [$h:ident] <;> first | rfl | prop_close_rule_leaf))))

/-- Reduces `treeS` in the subject obligation, splits every subject branch, and closes each leaf
by instantiating `res` and composing with the precomputed rule tree `h`. -/
macro "prop_close_subject " h:ident : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  simp only [Sym.Tree.denote, Sym.Cond.holds, Sym.Term.eval, Sym.binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  try simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  try simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Bool.false_eq_true, Bool.true_eq_false, not_false_eq_true, not_true_eq_false, eq_self, ↓reduceIte,
    Sym.decide_any_eq_true, Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, ne_eq, UInt64.reduceToNat] at *
  repeat' sym_split
  all_goals prop_subject_leaf $h))

/-! ## Curated Lemma Library for Automatic Proof Maintenance (Stage 1 & Stage 2) -/

theorem nat_div_add_mod (x d : Nat) : (x / d) * d + x % d = x := by
  rw [Nat.mul_comm, Nat.div_add_mod]

theorem nat_sub_mod_eq_div_mul (x d : Nat) : x - x % d = (x / d) * d := by
  have h := nat_div_add_mod x d
  omega

theorem nat_div_mul_le (x d : Nat) : (x / d) * d ≤ x :=
  Nat.div_mul_le_self x d

theorem nat_mul_div_le (x d : Nat) : d * (x / d) ≤ x :=
  Nat.mul_div_le x d

theorem nat_div_le_self (x d : Nat) : x / d ≤ x :=
  Nat.div_le_self x d

theorem nat_mod_le (x d : Nat) : x % d ≤ x :=
  Nat.mod_le x d

theorem nat_mod_lt {x d : Nat} (hd : 0 < d) : x % d < d :=
  Nat.mod_lt x hd

theorem nat_shiftRight_le (x k : Nat) : x >>> k ≤ x := by
  rw [Nat.shiftRight_eq_div_pow]
  exact Nat.div_le_self x (2 ^ k)

theorem nat_shiftRight_shiftLeft_eq_div_mul (x k : Nat) :
    (x >>> k) <<< k = (x / 2 ^ k) * 2 ^ k := by
  rw [Nat.shiftRight_eq_div_pow, Nat.shiftLeft_eq]

theorem nat_shiftRight_shiftLeft_le (x k : Nat) : (x >>> k) <<< k ≤ x := by
  rw [nat_shiftRight_shiftLeft_eq_div_mul]
  exact Nat.div_mul_le_self x (2 ^ k)

theorem nat_and_le_left (a b : Nat) : (a &&& b) ≤ a :=
  Nat.and_le_left

theorem nat_and_le_right (a b : Nat) : (a &&& b) ≤ b :=
  Nat.and_le_right

theorem nat_and_zero (a : Nat) : a &&& 0 = 0 := by simp

theorem nat_zero_and (a : Nat) : 0 &&& a = 0 := by simp

theorem nat_and_self (a : Nat) : a &&& a = a := by simp

theorem nat_or_zero (a : Nat) : a ||| 0 = a := by simp

theorem nat_zero_or (a : Nat) : 0 ||| a = a := by simp

theorem nat_or_self (a : Nat) : a ||| a = a := by simp

theorem nat_xor_zero (a : Nat) : a ^^^ 0 = a := by simp

theorem nat_zero_xor (a : Nat) : 0 ^^^ a = a := by simp

theorem nat_xor_self (a : Nat) : a ^^^ a = 0 := by simp

theorem nat_ceil_div_eq {n d : Nat} (hd : 0 < d) :
    (n + d - 1) / d = if n % d = 0 then n / d else n / d + 1 := by
  have hdm := nat_div_add_mod n d
  have hmlt := Nat.mod_lt n hd
  by_cases hm : n % d = 0
  · simp only [hm, ↓reduceIte]
    have hn : n = (n / d) * d := by omega
    have hrewrite : n + d - 1 = (d - 1) + (n / d) * d := by omega
    rw [hrewrite, Nat.add_mul_div_right _ _ hd, Nat.div_eq_of_lt (by omega), Nat.zero_add]
  · simp only [hm, ↓reduceIte]
    have hrewrite : n + d - 1 = (n % d - 1) + (n / d + 1) * d := by
      rw [Nat.add_mul, Nat.one_mul]; omega
    rw [hrewrite, Nat.add_mul_div_right _ _ hd, Nat.div_eq_of_lt (by omega), Nat.zero_add]

theorem nat_ceil_div_mul_ge {n d : Nat} (hd : 0 < d) :
    n ≤ ((n + d - 1) / d) * d := by
  rw [nat_ceil_div_eq hd]
  have hdm := nat_div_add_mod n d
  have hmlt := Nat.mod_lt n hd
  split
  · omega
  · rw [Nat.add_mul, Nat.one_mul]; omega

theorem nat_ceil_div_mul_lt {n d : Nat} (hd : 0 < d) :
    ((n + d - 1) / d) * d < n + d := by
  rw [nat_ceil_div_eq hd]
  have hdm := nat_div_add_mod n d
  have hmlt := Nat.mod_lt n hd
  split
  · omega
  · rw [Nat.add_mul, Nat.one_mul]; omega

theorem nat_mul_sub_add {a b c : Nat} (h : b ≤ c) : a * (c - b) + a * b = a * c := by
  rw [Nat.mul_sub, Nat.sub_add_cancel (Nat.mul_le_mul_left a h)]

theorem nat_sub_mul_add {a b c : Nat} (h : b ≤ c) : (c - b) * a + b * a = c * a := by
  rw [Nat.sub_mul, Nat.sub_add_cancel (Nat.mul_le_mul_right a h)]

theorem nat_mul_le_of_le_left {a b c : Nat} (h : a ≤ b) : a * c ≤ b * c :=
  Nat.mul_le_mul_right c h

theorem nat_mul_le_of_le_right {a b c : Nat} (h : b ≤ c) : a * b ≤ a * c :=
  Nat.mul_le_mul_left a h

/-- Scans expressions for bitwise/division/modulo/shift subterms (bounded to 16 atoms per kind)
so `prop_lemma_facts` injects only directly relevant linear facts for `omega`. -/
private def collectBinAtoms (fnName : Name) (arity : Nat) (e : Expr)
    (acc : Array (Expr × Expr)) : Array (Expr × Expr) :=
  if acc.size >= 16 || e.hasLooseBVars then acc else
  let acc :=
    if e.isAppOfArity fnName arity then
      let a := e.getArg! (arity - 2)
      let b := e.getArg! (arity - 1)
      if !a.hasLooseBVars && !b.hasLooseBVars && !acc.contains (a, b) then
        acc.push (a, b)
      else acc
    else acc
  match e with
  | .app f x => collectBinAtoms fnName arity x (collectBinAtoms fnName arity f acc)
  | .mdata _ b => collectBinAtoms fnName arity b acc
  | _ => acc

/-- Injects bounded verified arithmetic/bitwise/division facts for atoms present in the
current goal and local context (Stage 1: lemma reuse). -/
elab "prop_lemma_facts" : tactic => withMainContext do
  let mut exprs : Array Expr := #[]
  for d in ← getLCtx do
    if !d.isImplementationDetail then
      exprs := exprs.push (← instantiateMVars d.type)
  exprs := exprs.push (← instantiateMVars (← getMainTarget))
  let mut andAtoms : Array (Expr × Expr) := #[]
  let mut divAtoms : Array (Expr × Expr) := #[]
  let mut modAtoms : Array (Expr × Expr) := #[]
  let mut shrAtoms : Array (Expr × Expr) := #[]
  for e in exprs do
    andAtoms := collectBinAtoms ``HAnd.hAnd 6 e andAtoms
    divAtoms := collectBinAtoms ``HDiv.hDiv 6 e divAtoms
    modAtoms := collectBinAtoms ``HMod.hMod 6 e modAtoms
    shrAtoms := collectBinAtoms ``HShiftRight.hShiftRight 6 e shrAtoms
  for (a, b) in andAtoms do
    if (← inferType a) == mkConst ``Nat && (← inferType b) == mkConst ``Nat then
      let sa ← Term.exprToSyntax a
      let sb ← Term.exprToSyntax b
      evalTactic (← `(tactic| try have := nat_and_le_left $sa $sb))
      evalTactic (← `(tactic| try have := nat_and_le_right $sa $sb))
  for (a, b) in divAtoms do
    if (← inferType a) == mkConst ``Nat && (← inferType b) == mkConst ``Nat then
      let sa ← Term.exprToSyntax a
      let sb ← Term.exprToSyntax b
      evalTactic (← `(tactic| try have := nat_div_le_self $sa $sb))
      evalTactic (← `(tactic| try have := nat_div_add_mod $sa $sb))
      evalTactic (← `(tactic| try have := nat_div_mul_le $sa $sb))
      evalTactic (← `(tactic| try have := nat_mul_div_le $sa $sb))
      evalTactic (← `(tactic| try have : $sa % $sb < $sb := nat_mod_lt (by omega)))
  for (a, b) in modAtoms do
    if (← inferType a) == mkConst ``Nat && (← inferType b) == mkConst ``Nat then
      let sa ← Term.exprToSyntax a
      let sb ← Term.exprToSyntax b
      evalTactic (← `(tactic| try have := nat_mod_le $sa $sb))
      evalTactic (← `(tactic| try have := nat_div_add_mod $sa $sb))
      evalTactic (← `(tactic| try have : $sa % $sb < $sb := nat_mod_lt (by omega)))
  for (a, b) in shrAtoms do
    if (← inferType a) == mkConst ``Nat && (← inferType b) == mkConst ``Nat then
      let sa ← Term.exprToSyntax a
      let sb ← Term.exprToSyntax b
      evalTactic (← `(tactic| try have := nat_shiftRight_le $sa $sb))
      evalTactic (← `(tactic| try have := nat_shiftRight_shiftLeft_le $sa $sb))

/-- Stage 1 leaf closer (lemma reuse): extends `sym_leaf` with curated bitwise, division,
modulo, shift, and alignment lemmas before stripping `% 2^64` and invoking `omega`. -/
macro "prop_lemma_leaf" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  first
    | sym_leaf
    | ((try simp_all only [Outcome.returned.injEq, List.cons.injEq, and_true, reduceCtorEq,
        ← UInt64.toNat_inj, UInt64.toNat_ofNat, UInt64.toNat_ofNat', UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt,
        Nat.reducePow, Nat.reduceMod, Nat.mod_mod, UInt64.reduceToNat, Nat.one_mul,
        UInt64.toNat_and, UInt64.toNat_or, UInt64.toNat_xor,
        nat_and_zero, nat_zero_and, nat_and_self, nat_or_zero, nat_zero_or, nat_or_self,
        nat_xor_zero, nat_zero_xor, nat_xor_self,
        ge_iff_le, gt_iff_lt, ↓Sym.decide_any_eq_true, ↓Sym.decide_any_eq_false,
        not_true_eq_false, not_false_eq_true, Decidable.not_not,
        Bool.false_eq_true, Nat.reduceBEq, Nat.reduceBNe]) <;>
       prop_lemma_facts <;>
       (try simp (disch := omega) only [Sym.allOnes_shiftRight, Nat.sub_sub_self,
         Nat.mod_eq_of_lt, nat_ceil_div_eq, Nat.mul_div_cancel, Nat.mul_div_cancel_left] at *) <;>
       (try simp only [nat_shiftRight_shiftLeft_eq_div_mul, Nat.shiftLeft_eq] at *) <;>
       (try simp (disch := decide) only [Sym.and_lit_mask, Nat.shiftRight_eq_div_pow,
         Nat.reducePow, Nat.reduceAdd] at *) <;>
       prop_lemma_facts <;>
       (try simp (disch := omega) only [Nat.mod_eq_of_lt] at *) <;>
       first
         | omega
         | (simp_all; done)
         | (pow2_facts; (try simp only [Nat.reducePow, Nat.pow_zero] at *); omega)
         | (simp_all only [Nat.mul_comm, Nat.mul_assoc]; omega))))

theorem nat_mul_bound (ca cb : Nat) {a b p : Nat} (ha : a ≤ ca) (hb : b ≤ cb) (hp : ca * cb ≤ p) :
    a * b ≤ p :=
  Nat.le_trans (Nat.mul_le_mul ha hb) hp

/-- Fast O(n) multiplication upper-bound fact generator (Stage 2): reads numeric upper bounds
already present in local hypotheses (`x ≤ C`, `x < C`, `¬(C < x)`, `¬(C ≤ x)`) without any
search loop, and instantiates `Nat.mul_le_mul` and `nat_sub_mul_add` on `a * b` atoms. -/
elab "prop_mul_bound_facts" : tactic => withMainContext do
  let mut mulAtoms : Array (Expr × Expr) := #[]
  let mut bounds : Array (Expr × Nat) := #[]
  let mut rels : Array (Expr × Expr) := #[]
  let recordBound (bs : Array (Expr × Nat)) (e : Expr) (c : Nat) : Array (Expr × Nat) :=
    if c >= 18446744073709551615 then bs
    else match bs.findIdx? (fun p => p.1 == e) with
      | some idx => if c < bs[idx]!.2 then bs.set! idx (e, c) else bs
      | none => if bs.size < 24 then bs.push (e, c) else bs
  let extractNatLit (e : Expr) : Option Nat :=
    match e.consumeMData with
    | .lit (.natVal n) => some n
    | e' =>
      if e'.isAppOfArity ``OfNat.ofNat 3 then
        match (e'.getArg! 1).consumeMData with
        | .lit (.natVal n) => some n
        | _ => none
      else none
  let collectBounds (ty : Expr) (bs : Array (Expr × Nat)) (rs : Array (Expr × Expr)) :
      Array (Expr × Nat) × Array (Expr × Expr) :=
    let ty := ty.consumeMData
    if ty.isAppOfArity ``LE.le 4 then
      let lhs := ty.getArg! 2
      let rhs := ty.getArg! 3
      match extractNatLit rhs with
      | some c => (recordBound bs lhs c, rs)
      | none => (bs, if rs.size < 24 then rs.push (lhs, rhs) else rs)
    else if ty.isAppOfArity ``LT.lt 4 then
      let lhs := ty.getArg! 2
      let rhs := ty.getArg! 3
      match extractNatLit rhs with
      | some c => (if c > 0 then recordBound bs lhs (c - 1) else bs, rs)
      | none => (bs, if rs.size < 24 then rs.push (lhs, rhs) else rs)
    else if ty.isAppOfArity ``GE.ge 4 then
      let lhs := ty.getArg! 2
      let rhs := ty.getArg! 3
      -- lhs ≥ rhs  ==>  rhs ≤ lhs
      match extractNatLit lhs with
      | some c => (recordBound bs rhs c, rs)
      | none => (bs, if rs.size < 24 then rs.push (rhs, lhs) else rs)
    else if ty.isAppOfArity ``GT.gt 4 then
      let lhs := ty.getArg! 2
      let rhs := ty.getArg! 3
      -- lhs > rhs  ==>  rhs < lhs
      match extractNatLit lhs with
      | some c => (if c > 0 then recordBound bs rhs (c - 1) else bs, rs)
      | none => (bs, if rs.size < 24 then rs.push (rhs, lhs) else rs)
    else if ty.isAppOfArity ``Not 1 then
      let inner := (ty.getArg! 0).consumeMData
      if inner.isAppOfArity ``LT.lt 4 then
        let lhs := inner.getArg! 2
        let rhs := inner.getArg! 3
        -- ¬ (lhs < rhs)  ==>  rhs ≤ lhs
        match extractNatLit lhs with
        | some c => (recordBound bs rhs c, rs)
        | none => (bs, if rs.size < 24 then rs.push (rhs, lhs) else rs)
      else if inner.isAppOfArity ``LE.le 4 then
        let lhs := inner.getArg! 2
        let rhs := inner.getArg! 3
        -- ¬ (lhs ≤ rhs)  ==>  rhs < lhs
        match extractNatLit lhs with
        | some c => (if c > 0 then recordBound bs rhs (c - 1) else bs, rs)
        | none => (bs, if rs.size < 24 then rs.push (rhs, lhs) else rs)
      else if inner.isAppOfArity ``GT.gt 4 then
        let lhs := inner.getArg! 2
        let rhs := inner.getArg! 3
        -- ¬ (lhs > rhs)  ==>  lhs ≤ rhs
        match extractNatLit rhs with
        | some c => (recordBound bs lhs c, rs)
        | none => (bs, if rs.size < 24 then rs.push (lhs, rhs) else rs)
      else if inner.isAppOfArity ``GE.ge 4 then
        let lhs := inner.getArg! 2
        let rhs := inner.getArg! 3
        -- ¬ (lhs ≥ rhs)  ==>  lhs < rhs
        match extractNatLit rhs with
        | some c => (if c > 0 then recordBound bs lhs (c - 1) else bs, rs)
        | none => (bs, if rs.size < 24 then rs.push (lhs, rhs) else rs)
      else (bs, rs)
    else (bs, rs)
  let collectMul (e : Expr) (muls : Array (Expr × Expr)) : MetaM (Array (Expr × Expr)) := do
    let refM ← IO.mkRef muls
    let _ ← e.forEach fun sub => do
      if sub.hasLooseBVars then return
      if sub.isAppOfArity ``HMul.hMul 6 then
        let a := sub.getArg! 4
        let b := sub.getArg! 5
        if !a.hasLooseBVars && !b.hasLooseBVars then
          refM.modify fun arr =>
            if arr.size < 8 && !arr.any (fun p => p.1 == a && p.2 == b) then arr.push (a, b) else arr
    return (← refM.get)
  let lctx ← getLCtx
  for decl in lctx do
    if !decl.isImplementationDetail then
      let ty ← instantiateMVars decl.type
      let (bs', rs') := collectBounds ty bounds rels
      bounds := bs'
      rels := rs'
      mulAtoms ← collectMul ty mulAtoms
  -- One transitive pass: if `x ≤ y` and `y ≤ C`, then `x ≤ C`.
  for _ in [0, 1] do
    for (lo, hi) in rels do
      if let some (_, c) := bounds.find? (fun p => p.1 == hi) then
        bounds := recordBound bounds lo c
  let goal ← instantiateMVars (← getMainTarget)
  mulAtoms ← collectMul goal mulAtoms
  let lookupBound (e : Expr) : Option Nat :=
    match extractNatLit e with
    | some c => some c
    | none =>
      match bounds.find? (fun p => p.1 == e) with
      | some (_, c) => some c
      | none =>
        -- For `x - y`, `x - y ≤ x ≤ C`.
        if e.isAppOfArity ``HSub.hSub 6 then
          match bounds.find? (fun p => p.1 == e.getArg! 4) with
          | some (_, c) => some c
          | none => none
        else none
  for (a, b) in mulAtoms do
    if (← inferType a) == mkConst ``Nat && (← inferType b) == mkConst ``Nat then
      let sa ← Term.exprToSyntax a
      let sb ← Term.exprToSyntax b
      if a.isAppOfArity ``HSub.hSub 6 then
        let x := a.getArg! 4
        let y := a.getArg! 5
        if !x.hasLooseBVars && !y.hasLooseBVars && (← inferType x) == mkConst ``Nat then
          let sx ← Term.exprToSyntax x
          let sy ← Term.exprToSyntax y
          evalTactic (← `(tactic| try have : ($sx - $sy) * $sb ≤ $sx * $sb := Nat.mul_le_mul_right $sb (Nat.sub_le $sx $sy)))
          evalTactic (← `(tactic| try have : $sy * $sb ≤ $sx * $sb := Nat.mul_le_mul_right $sb (by omega)))
          evalTactic (← `(tactic| try have : ($sx - $sy) * $sb + $sy * $sb = $sx * $sb := nat_sub_mul_add (by omega)))
      if let (some ca, some cb) := (lookupBound a, lookupBound b) then
        let prod := ca * cb
        if prod < 18446744073709551616 then
          let sca := Syntax.mkNumLit (toString ca)
          let scb := Syntax.mkNumLit (toString cb)
          let sprod := Syntax.mkNumLit (toString prod)
          evalTactic (← `(tactic| try have : $sa * $sb ≤ $sprod := nat_mul_bound $sca $scb (by omega) (by omega) (by decide)))

/-- Stage 2 leaf closer (checked decomposition + algebraic discharge):
handles bounded nonlinear multiplication, distributivity, and subtraction-under-multiplication
without introducing any `opaque` constants or axioms outside the pinned set. -/
macro "prop_decomp_leaf" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  (try simp_all only [Outcome.returned.injEq, List.cons.injEq, and_true, reduceCtorEq,
      ← UInt64.toNat_inj, UInt64.toNat_ofNat, UInt64.toNat_ofNat', UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt,
      Nat.reducePow, Nat.reduceMod, Nat.mod_mod, UInt64.reduceToNat, Nat.one_mul,
      UInt64.toNat_and, UInt64.toNat_or, UInt64.toNat_xor,
      nat_and_zero, nat_zero_and, nat_and_self, nat_or_zero, nat_zero_or, nat_or_self,
      nat_xor_zero, nat_zero_xor, nat_xor_self,
      ge_iff_le, Sym.decide_any_eq_true, Sym.decide_any_eq_false,
      not_true_eq_false, not_false_eq_true, Decidable.not_not,
      Bool.false_eq_true, Nat.reduceBEq, Nat.reduceBNe]) <;>
  prop_lemma_facts <;>
  prop_mul_bound_facts <;>
  (try simp (disch := omega) only [Sym.allOnes_shiftRight, Nat.sub_sub_self,
    Nat.mod_eq_of_lt, nat_ceil_div_eq, nat_mul_sub_add, nat_sub_mul_add,
    Nat.mul_div_cancel, Nat.mul_div_cancel_left] at *) <;>
  (try simp only [nat_shiftRight_shiftLeft_eq_div_mul, Nat.shiftLeft_eq] at *) <;>
  (try simp (disch := decide) only [Sym.and_lit_mask, Nat.shiftRight_eq_div_pow,
    Nat.reducePow, Nat.reduceAdd] at *) <;>
  prop_mul_bound_facts <;>
  (try simp (disch := omega) only [Nat.mod_eq_of_lt, nat_mul_sub_add, nat_sub_mul_add] at *) <;>
  first
    | omega
    | (simp_all; done)
    | ((try simp only [Nat.mul_add, Nat.add_mul, Nat.mul_sub, Nat.sub_mul, Nat.mul_comm, Nat.mul_assoc] at *); first | omega | (simp_all; done))))

/-- Generic total-leaf closer parameterized by leaf strategy tactic. -/
macro "prop_total_leaf_with " leaf:tactic : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  first
    | exact ⟨0, rfl, Or.inl rfl⟩
    | exact ⟨1, rfl, Or.inr rfl⟩
    | (exfalso; $leaf)
    | (refine ⟨0, ?_, Or.inl rfl⟩; $leaf)
    | (refine ⟨1, ?_, Or.inr rfl⟩; $leaf)
    | ((try simp only [Outcome.returned.injEq, List.cons.injEq, and_true] at *);
       first
         | (exfalso; $leaf)
         | (refine ⟨0, by (skip; $leaf), Or.inl rfl⟩)
         | (refine ⟨1, by (skip; $leaf), Or.inr rfl⟩))))

/-- Splits symbolic branches while immediately collapsing constant boolean conditions
(`0 != 0`, `1 != 0`, `false = true`, `true = true`) produced by short-circuit `&&`/`||`. -/
macro "prop_split_all" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  repeat' (
    first
      | simp only [Bool.false_eq_true, Bool.true_eq_false, eq_self, ↓reduceIte,
          not_false_eq_true, not_true_eq_false, bne_iff_ne, beq_iff_eq,
          ← UInt64.toNat_inj, UInt64.reduceToNat, Nat.reduceBEq, Nat.reduceBNe,
          Nat.reduceSub, ne_eq]
      | sym_split)))

/-- Generic rule-tree closer parameterized by leaf strategy tactic. -/
macro "prop_close_rule_leaf_with " leaf:tactic : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  simp only [Sym.Tree.denote, Sym.Cond.holds, Sym.Term.eval, Sym.binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  try simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  try simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Bool.false_eq_true, Bool.true_eq_false, not_false_eq_true, not_true_eq_false, eq_self, ↓reduceIte,
    ↓Sym.decide_any_eq_true, ↓Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, Nat.reduceSub, ne_eq, UInt64.reduceToNat] at *
  prop_split_all
  all_goals (skip; $leaf)))

/-- Generic subject-leaf closer parameterized by leaf strategy tactic. -/
macro "prop_subject_leaf_with " h:ident leaf:tactic : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  first
    | (exfalso; $leaf)
    | (prop_instantiate_leaf;
       first
         | (constructor; (skip; $leaf); (rw [$h:ident] <;> first | rfl | prop_close_rule_leaf_with $leaf))
         | (rw [$h:ident] <;> first | rfl | prop_close_rule_leaf_with $leaf))))

/-- Stage 1 (lemma reuse) rule-totality closer. -/
macro "prop_lemma_total" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  simp only [Sym.Tree.denote, Sym.Cond.holds, Sym.Term.eval, Sym.binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  try simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  try simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Bool.false_eq_true, Bool.true_eq_false, not_false_eq_true, not_true_eq_false, eq_self, ↓reduceIte,
    ↓Sym.decide_any_eq_true, ↓Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, Nat.reduceSub, ne_eq, UInt64.reduceToNat] at *
  prop_split_all
  all_goals prop_total_leaf_with prop_lemma_leaf))

/-- Stage 1 (lemma reuse) subject-satisfaction closer. -/
macro "prop_lemma_subject " h:ident : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  simp only [Sym.Tree.denote, Sym.Cond.holds, Sym.Term.eval, Sym.binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  try simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  try simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Bool.false_eq_true, Bool.true_eq_false, not_false_eq_true, not_true_eq_false, eq_self, ↓reduceIte,
    ↓Sym.decide_any_eq_true, ↓Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, Nat.reduceSub, ne_eq, UInt64.reduceToNat] at *
  prop_split_all
  all_goals prop_subject_leaf_with $h prop_lemma_leaf))

/-- Stage 2 (checked decomposition + algebraic discharge) rule-totality closer. -/
macro "prop_decomp_total" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  simp only [Sym.Tree.denote, Sym.Cond.holds, Sym.Term.eval, Sym.binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  try simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  try simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Bool.false_eq_true, Bool.true_eq_false, not_false_eq_true, not_true_eq_false, eq_self, ↓reduceIte,
    ↓Sym.decide_any_eq_true, ↓Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, Nat.reduceSub, ne_eq, UInt64.reduceToNat] at *
  prop_split_all
  all_goals prop_total_leaf_with prop_decomp_leaf))

/-- Stage 2 (checked decomposition + algebraic discharge) subject-satisfaction closer. -/
macro "prop_decomp_subject " h:ident : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  simp only [Sym.Tree.denote, Sym.Cond.holds, Sym.Term.eval, Sym.binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  try simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  try simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Bool.false_eq_true, Bool.true_eq_false, not_false_eq_true, not_true_eq_false, eq_self, ↓reduceIte,
    ↓Sym.decide_any_eq_true, ↓Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, Nat.reduceSub, ne_eq, UInt64.reduceToNat] at *
  prop_split_all
  all_goals prop_subject_leaf_with $h prop_decomp_leaf))

/-- Per-leaf deterministic ladder: tries Stage 0 (`sym_leaf`), then Stage 1 (`prop_lemma_leaf`),
then Stage 2 (`prop_decomp_leaf`) without re-unfolding the outer IR tree. -/
macro "prop_maintain_leaf" : tactic => `(tactic|
  first
    | sym_leaf
    | prop_lemma_leaf
    | prop_decomp_leaf)

/-- Unified bounded deterministic maintenance ladder for rule totality:
unfolds the symbolic tree once and applies the Stage 0 → Stage 1 → Stage 2 ladder per leaf. -/
macro "prop_maintain_total" : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  simp only [Sym.Tree.denote, Sym.Cond.holds, Sym.Term.eval, Sym.binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  try simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  try simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Bool.false_eq_true, Bool.true_eq_false, not_false_eq_true, not_true_eq_false, eq_self, ↓reduceIte,
    ↓Sym.decide_any_eq_true, ↓Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, Nat.reduceSub, ne_eq, UInt64.reduceToNat] at *
  prop_split_all
  all_goals prop_total_leaf_with prop_maintain_leaf))

/-- Unified bounded deterministic maintenance ladder for subject satisfaction:
unfolds the symbolic tree once and applies the Stage 0 → Stage 1 → Stage 2 ladder per leaf. -/
macro "prop_maintain_subject " h:ident : tactic => `(tactic| set_option linter.unusedSimpArgs false in (
  simp only [Sym.Tree.denote, Sym.Cond.holds, Sym.Term.eval, Sym.binVal, List.getD,
    List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some, List.map]
  try simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  try simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Bool.false_eq_true, Bool.true_eq_false, not_false_eq_true, not_true_eq_false, eq_self, ↓reduceIte,
    ↓Sym.decide_any_eq_true, ↓Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, Nat.reduceSub, ne_eq, UInt64.reduceToNat] at *
  prop_split_all
  all_goals prop_subject_leaf_with $h prop_maintain_leaf))

/-! ## Stage 3: Finite-Domain Exact Kernel Decision (`u8` / `bool` domains `≤ 512`) -/

/-- Decidable check that a symbolic tree evaluates to a boolean word (`0` or `1`) at `args`. -/
def treeReturnsBool (t : Sym.Tree) (args : List UInt64) : Bool :=
  match t.denote args with
  | .returned [b] => b == 0 || b == 1
  | _ => false

theorem treeReturnsBool_sound {t : Sym.Tree} {args : List UInt64}
    (h : treeReturnsBool t args = true) :
    ∃ b : UInt64, t.denote args = .returned [b] ∧ (b = 0 ∨ b = 1) := by
  unfold treeReturnsBool at h
  cases hd : t.denote args with
  | returned xs =>
    rw [hd] at h
    cases xs with
    | nil => cases h
    | cons b tl =>
      cases tl with
      | nil =>
        simp only [Bool.or_eq_true, beq_iff_eq] at h
        exact ⟨b, rfl, h⟩
      | cons _ _ => cases h
  | failed _ => rw [hd] at h; cases h
  | outOfFuel => rw [hd] at h; cases h
  | unreachable => rw [hd] at h; cases h
  | unsupported => rw [hd] at h; cases h

def isReturnedOne : Outcome → Bool
  | .returned [b] => b == 1
  | _ => false

theorem isReturnedOne_sound {o : Outcome} (h : isReturnedOne o = true) :
    o = .returned [1] := by
  cases o with
  | returned xs =>
    cases xs with
    | nil => cases h
    | cons b tl =>
      cases tl with
      | nil =>
        simp only [isReturnedOne, beq_iff_eq] at h
        subst h; rfl
      | cons _ _ => cases h
  | failed _ => cases h
  | outOfFuel => cases h
  | unreachable => cases h
  | unsupported => cases h

/-- Decidable check that subject tree `tS` returns a single scalar in `resBound` (0 = unbounded `u64`,
2 = `bool`, 256 = `u8`, 65536 = `u16`, 4294967296 = `u32`) and rule tree `tR` returns `[1]`. -/
def treeSatisfiesRule (tS tR : Sym.Tree) (resBound : Nat) (args : List UInt64) : Bool :=
  match tS.denote args with
  | .returned [res] =>
    let okRes := if resBound == 0 then true else decide (res.toNat < resBound)
    okRes && isReturnedOne (tR.denote (args ++ [res]))
  | _ => false

theorem treeSatisfiesRule_sound_u64 {tS tR : Sym.Tree} {args : List UInt64}
    (h : treeSatisfiesRule tS tR 0 args = true) :
    ∃ res : UInt64, tS.denote args = .returned [res] ∧ tR.denote (args ++ [res]) = .returned [1] := by
  unfold treeSatisfiesRule at h
  cases hs : tS.denote args with
  | returned xs =>
    rw [hs] at h
    cases xs with
    | nil => cases h
    | cons res tl =>
      cases tl with
      | nil =>
        simp only [beq_self_eq_true, ↓reduceIte, Bool.true_and] at h
        exact ⟨res, rfl, isReturnedOne_sound h⟩
      | cons _ _ => cases h
  | failed _ => rw [hs] at h; cases h
  | outOfFuel => rw [hs] at h; cases h
  | unreachable => rw [hs] at h; cases h
  | unsupported => rw [hs] at h; cases h

theorem treeSatisfiesRule_sound_bound {tS tR : Sym.Tree} {bound : Nat} {args : List UInt64}
    (hbne : bound ≠ 0) (h : treeSatisfiesRule tS tR bound args = true) :
    ∃ res : UInt64,
      tS.denote args = .returned [res] ∧
      res.toNat < bound ∧
      tR.denote (args ++ [res]) = .returned [1] := by
  unfold treeSatisfiesRule at h
  cases hs : tS.denote args with
  | returned xs =>
    rw [hs] at h
    cases xs with
    | nil => cases h
    | cons res tl =>
      cases tl with
      | nil =>
        have hbeq : (bound == 0) = false := beq_false_of_ne hbne
        simp only [hbeq, Bool.false_eq_true, ↓reduceIte, Bool.and_eq_true, decide_eq_true_eq] at h
        exact ⟨res, rfl, h.1, isReturnedOne_sound h.2⟩
      | cons _ _ => cases h
  | failed _ => rw [hs] at h; cases h
  | outOfFuel => rw [hs] at h; cases h
  | unreachable => rw [hs] at h; cases h
  | unsupported => rw [hs] at h; cases h

theorem treeSatisfiesRule_sound_bool {tS tR : Sym.Tree} {args : List UInt64}
    (h : treeSatisfiesRule tS tR 2 args = true) :
    ∃ res : UInt64,
      tS.denote args = .returned [res] ∧
      (res = 0 ∨ res = 1) ∧
      tR.denote (args ++ [res]) = .returned [1] := by
  obtain ⟨res, hs, hlt, hr⟩ := treeSatisfiesRule_sound_bound (by decide) h
  have hbool : res = 0 ∨ res = 1 := by
    have hcases : res.toNat = 0 ∨ res.toNat = 1 := by omega
    cases hcases with
    | inl h0 => exact Or.inl (UInt64.toNat_inj.mp h0)
    | inr h1 => exact Or.inr (UInt64.toNat_inj.mp h1)
  exact ⟨res, hs, hbool, hr⟩

def isReturnedWord (v : UInt64) : Outcome → Bool
  | .returned [b] => b == v
  | _ => false

theorem isReturnedWord_sound {v : UInt64} {o : Outcome} (h : isReturnedWord v o = true) :
    o = .returned [v] := by
  cases o with
  | returned xs =>
    cases xs with
    | nil => cases h
    | cons b tl =>
      cases tl with
      | nil =>
        simp only [isReturnedWord, beq_iff_eq] at h
        subst h; rfl
      | cons _ _ => cases h
  | failed _ => cases h
  | outOfFuel => cases h
  | unreachable => cases h
  | unsupported => cases h

/-- Decidable check that subject tree `tS` and reference tree `tR` both return the same single
word at `args`, and that it lies in `resBound` (`0` = unbounded `u64`). -/
def treeAgrees (tS tR : Sym.Tree) (resBound : Nat) (args : List UInt64) : Bool :=
  match tS.denote args with
  | .returned [res] =>
    let okRes := if resBound == 0 then true else decide (res.toNat < resBound)
    okRes && isReturnedWord res (tR.denote args)
  | _ => false

theorem treeAgrees_sound {tS tR : Sym.Tree} {bound : Nat} {args : List UInt64}
    (h : treeAgrees tS tR bound args = true) :
    ∃ res : UInt64,
      tS.denote args = .returned [res] ∧
      (bound ≠ 0 → res.toNat < bound) ∧
      tR.denote args = .returned [res] := by
  unfold treeAgrees at h
  cases hs : tS.denote args with
  | returned xs =>
    rw [hs] at h
    cases xs with
    | nil => cases h
    | cons res tl =>
      cases tl with
      | nil =>
        refine ⟨res, rfl, ?_, ?_⟩
        · intro hb
          have hbeq : (bound == 0) = false := beq_false_of_ne hb
          simp only [hbeq, Bool.false_eq_true, ↓reduceIte, Bool.and_eq_true,
            decide_eq_true_eq] at h
          exact h.1
        · simp only [Bool.and_eq_true] at h
          exact isReturnedWord_sound h.2
      | cons _ _ => cases h
  | failed _ => rw [hs] at h; cases h
  | outOfFuel => rw [hs] at h; cases h
  | unreachable => rw [hs] at h; cases h
  | unsupported => rw [hs] at h; cases h

theorem treeAgrees_sound_u64 {tS tR : Sym.Tree} {args : List UInt64}
    (h : treeAgrees tS tR 0 args = true) :
    ∃ res : UInt64, tS.denote args = .returned [res] ∧ tR.denote args = .returned [res] := by
  obtain ⟨res, hs, _, hr⟩ := treeAgrees_sound h
  exact ⟨res, hs, hr⟩

theorem treeAgrees_sound_bound {tS tR : Sym.Tree} {bound : Nat} {args : List UInt64}
    (hbne : bound ≠ 0) (h : treeAgrees tS tR bound args = true) :
    ∃ res : UInt64,
      tS.denote args = .returned [res] ∧ res.toNat < bound ∧ tR.denote args = .returned [res] := by
  obtain ⟨res, hs, hb, hr⟩ := treeAgrees_sound h
  exact ⟨res, hs, hb hbne, hr⟩

theorem treeAgrees_sound_bool {tS tR : Sym.Tree} {args : List UInt64}
    (h : treeAgrees tS tR 2 args = true) :
    ∃ res : UInt64,
      tS.denote args = .returned [res] ∧ (res = 0 ∨ res = 1) ∧ tR.denote args = .returned [res] := by
  obtain ⟨res, hs, hlt, hr⟩ := treeAgrees_sound_bound (by decide) h
  have hcases : res.toNat = 0 ∨ res.toNat = 1 := by omega
  refine ⟨res, hs, ?_, hr⟩
  cases hcases with
  | inl h0 => exact Or.inl (UInt64.toNat_inj.mp h0)
  | inr h1 => exact Or.inr (UInt64.toNat_inj.mp h1)

/-- Exhaustive kernel-checked enumerator over `[0 .. bound)` for 1-parameter finite domains (`u8`/`bool`). -/
def allRange (bound : Nat) (p : UInt64 → Bool) : Bool :=
  (List.range bound).all fun i => p (UInt64.ofNat i)

theorem allRange_sound {bound : Nat} {p : UInt64 → Bool}
    (h : allRange bound p = true) {x : UInt64} (hx : x.toNat < bound) :
    p x = true := by
  unfold allRange at h
  rw [List.all_eq_true] at h
  have hmem : x.toNat ∈ List.range bound := List.mem_range.mpr hx
  have hp := h x.toNat hmem
  rwa [UInt64.ofNat_toNat] at hp

/-- Exhaustive kernel-checked enumerator over `[0 .. b0) × [0 .. b1)` for 2-parameter finite domains. -/
def allRange2 (b0 b1 : Nat) (p : UInt64 → UInt64 → Bool) : Bool :=
  (List.range b0).all fun i => (List.range b1).all fun j => p (UInt64.ofNat i) (UInt64.ofNat j)

theorem allRange2_sound {b0 b1 : Nat} {p : UInt64 → UInt64 → Bool}
    (h : allRange2 b0 b1 p = true) {x y : UInt64} (hx : x.toNat < b0) (hy : y.toNat < b1) :
    p x y = true := by
  unfold allRange2 at h
  rw [List.all_eq_true] at h
  have hx' := h x.toNat (List.mem_range.mpr hx)
  rw [List.all_eq_true] at hx'
  have hxy := hx' y.toNat (List.mem_range.mpr hy)
  rwa [UInt64.ofNat_toNat, UInt64.ofNat_toNat] at hxy

theorem bool_toNat_lt_two {x : UInt64} (h : x = 0 ∨ x = 1) : x.toNat < 2 := by
  cases h with
  | inl h0 => subst h0; decide
  | inr h1 => subst h1; decide

private def extractNormalizedTree (h : Ident) : TacticM Expr := do
  let fvar ← getFVarFromUserName h.getId
  let ty ← instantiateMVars (← inferType fvar)
  let some e := ty.find? (fun e => e.isAppOfArity ``Sym.Tree.denote 2 && !(e.getArg! 1).hasLooseBVars)
    | throwError "prop_finite: no normalized `Sym.Tree.denote` in `{h}`"
  return e.getArg! 1

/-- Stage 3 (finite-domain kernel decision) for 1-parameter `u8`/`bool` subject obligations.
`resBound`: `0` (`u64`), `2` (`bool`), `256` (`u8`), `65536` (`u16`), `4294967296` (`u32`). -/
elab "prop_finite_subject_1 " hS:ident hR:ident b0:num resBound:num x0:ident : tactic =>
  withMainContext do
    let tS ← extractNormalizedTree hS
    let tR ← extractNormalizedTree hR
    let stS ← Term.exprToSyntax tS
    let stR ← Term.exprToSyntax tR
    let rb := resBound.getNat
    evalTactic (← `(tactic| (
      have hFinS : ExecutableProperty.allRange $b0
          (fun a0 => ExecutableProperty.treeSatisfiesRule $stS $stR $resBound [a0]) = true := by
        decide +kernel
      have hx0Bound : ($x0 : UInt64).toNat < $b0 := by
        first | assumption | (apply ExecutableProperty.bool_toNat_lt_two; assumption)
      have hSat := ExecutableProperty.allRange_sound hFinS hx0Bound)))
    if rb == 0 then
      evalTactic (← `(tactic| (
        obtain ⟨res, hResS, hResR⟩ := ExecutableProperty.treeSatisfiesRule_sound_u64 hSat
        refine ⟨res, hResS, ?_⟩
        rw [$hR:ident [$x0, res] rfl]
        exact hResR)))
    else if rb == 2 then
      evalTactic (← `(tactic| (
        obtain ⟨res, hResS, hResDom, hResR⟩ := ExecutableProperty.treeSatisfiesRule_sound_bool hSat
        refine ⟨res, hResS, hResDom, ?_⟩
        rw [$hR:ident [$x0, res] rfl]
        exact hResR)))
    else
      evalTactic (← `(tactic| (
        obtain ⟨res, hResS, hResDom, hResR⟩ := ExecutableProperty.treeSatisfiesRule_sound_bound (by decide) hSat
        refine ⟨res, hResS, hResDom, ?_⟩
        rw [$hR:ident [$x0, res] rfl]
        exact hResR)))

/-- Stage 3 (finite-domain kernel decision) for 2-parameter `u8`/`bool` subject obligations (`b0 * b1 ≤ 512`). -/
elab "prop_finite_subject_2 " hS:ident hR:ident b0:num b1:num resBound:num x0:ident x1:ident : tactic =>
  withMainContext do
    let tS ← extractNormalizedTree hS
    let tR ← extractNormalizedTree hR
    let stS ← Term.exprToSyntax tS
    let stR ← Term.exprToSyntax tR
    let rb := resBound.getNat
    evalTactic (← `(tactic| (
      have hFinS : ExecutableProperty.allRange2 $b0 $b1
          (fun a0 a1 => ExecutableProperty.treeSatisfiesRule $stS $stR $resBound [a0, a1]) = true := by
        decide +kernel
      have hx0Bound : ($x0 : UInt64).toNat < $b0 := by
        first | assumption | (apply ExecutableProperty.bool_toNat_lt_two; assumption)
      have hx1Bound : ($x1 : UInt64).toNat < $b1 := by
        first | assumption | (apply ExecutableProperty.bool_toNat_lt_two; assumption)
      have hSat := ExecutableProperty.allRange2_sound hFinS hx0Bound hx1Bound)))
    if rb == 0 then
      evalTactic (← `(tactic| (
        obtain ⟨res, hResS, hResR⟩ := ExecutableProperty.treeSatisfiesRule_sound_u64 hSat
        refine ⟨res, hResS, ?_⟩
        rw [$hR:ident [$x0, $x1, res] rfl]
        exact hResR)))
    else if rb == 2 then
      evalTactic (← `(tactic| (
        obtain ⟨res, hResS, hResDom, hResR⟩ := ExecutableProperty.treeSatisfiesRule_sound_bool hSat
        refine ⟨res, hResS, hResDom, ?_⟩
        rw [$hR:ident [$x0, $x1, res] rfl]
        exact hResR)))
    else
      evalTactic (← `(tactic| (
        obtain ⟨res, hResS, hResDom, hResR⟩ := ExecutableProperty.treeSatisfiesRule_sound_bound (by decide) hSat
        refine ⟨res, hResS, hResDom, ?_⟩
        rw [$hR:ident [$x0, $x1, res] rfl]
        exact hResR)))

/-- Stage 3 (finite-domain kernel decision) for 2-parameter `u8`/`bool` rule-totality obligations. -/
elab "prop_finite_total_2 " hR:ident b0:num b1:num x0:ident r0:ident : tactic =>
  withMainContext do
    let tR ← extractNormalizedTree hR
    let stR ← Term.exprToSyntax tR
    evalTactic (← `(tactic| (
      have hFinR : ExecutableProperty.allRange2 $b0 $b1
          (fun a0 a1 => ExecutableProperty.treeReturnsBool $stR [a0, a1]) = true := by
        decide +kernel
      have hx0Bound : ($x0 : UInt64).toNat < $b0 := by
        first | assumption | (apply ExecutableProperty.bool_toNat_lt_two; assumption)
      have hr0Bound : ($r0 : UInt64).toNat < $b1 := by
        first | assumption | (apply ExecutableProperty.bool_toNat_lt_two; assumption)
      exact ExecutableProperty.treeReturnsBool_sound (ExecutableProperty.allRange2_sound hFinR hx0Bound hr0Bound))))

/-- Closes `∃ res, tS = .returned [res] ∧ [dom(res) ∧] evalValid vbR args = .returned [res]`
from a kernel-decided agreement fact `hAgree : treeAgrees tS tR resBound args = true`. -/
private def closeFromAgreement (hR : Ident) (args : Array Term) (rb : Nat) : TacticM Unit := do
  if rb == 0 then
    evalTactic (← `(tactic| (
      obtain ⟨res, hResS, hResR⟩ := ExecutableProperty.treeAgrees_sound_u64 hAgree
      refine ⟨res, hResS, ?_⟩
      rw [$hR:ident [$args,*] rfl]
      exact hResR)))
  else if rb == 2 then
    evalTactic (← `(tactic| (
      obtain ⟨res, hResS, hResDom, hResR⟩ := ExecutableProperty.treeAgrees_sound_bool hAgree
      refine ⟨res, hResS, hResDom, ?_⟩
      rw [$hR:ident [$args,*] rfl]
      exact hResR)))
  else
    evalTactic (← `(tactic| (
      obtain ⟨res, hResS, hResDom, hResR⟩ := ExecutableProperty.treeAgrees_sound_bound (by decide) hAgree
      refine ⟨res, hResS, hResDom, ?_⟩
      rw [$hR:ident [$args,*] rfl]
      exact hResR)))

/-- Stage 3 (finite-domain kernel decision) for a 1-parameter `u8`/`bool` equivalence obligation. -/
elab "prop_finite_equiv_1 " hS:ident hR:ident b0:num resBound:num x0:ident : tactic =>
  withMainContext do
    let stS ← Term.exprToSyntax (← extractNormalizedTree hS)
    let stR ← Term.exprToSyntax (← extractNormalizedTree hR)
    evalTactic (← `(tactic| (
      have hFin : ExecutableProperty.allRange $b0
          (fun a0 => ExecutableProperty.treeAgrees $stS $stR $resBound [a0]) = true := by
        decide +kernel
      have hx0Bound : ($x0 : UInt64).toNat < $b0 := by
        first | assumption | (apply ExecutableProperty.bool_toNat_lt_two; assumption)
      have hAgree := ExecutableProperty.allRange_sound hFin hx0Bound)))
    closeFromAgreement hR #[⟨x0.raw⟩] resBound.getNat

/-- Stage 3 (finite-domain kernel decision) for a 2-parameter `u8`/`bool` equivalence obligation
(`b0 * b1 ≤ 512`). -/
elab "prop_finite_equiv_2 " hS:ident hR:ident b0:num b1:num resBound:num x0:ident x1:ident :
    tactic =>
  withMainContext do
    let stS ← Term.exprToSyntax (← extractNormalizedTree hS)
    let stR ← Term.exprToSyntax (← extractNormalizedTree hR)
    evalTactic (← `(tactic| (
      have hFin : ExecutableProperty.allRange2 $b0 $b1
          (fun a0 a1 => ExecutableProperty.treeAgrees $stS $stR $resBound [a0, a1]) = true := by
        decide +kernel
      have hx0Bound : ($x0 : UInt64).toNat < $b0 := by
        first | assumption | (apply ExecutableProperty.bool_toNat_lt_two; assumption)
      have hx1Bound : ($x1 : UInt64).toNat < $b1 := by
        first | assumption | (apply ExecutableProperty.bool_toNat_lt_two; assumption)
      have hAgree := ExecutableProperty.allRange2_sound hFin hx0Bound hx1Bound)))
    closeFromAgreement hR #[⟨x0.raw⟩, ⟨x1.raw⟩] resBound.getNat

/-! ## Generic checked witness finder -/

def typeDomainValues : String → List UInt64
  | "bool" => [0, 1]
  | "u8" => [0, 1, 2, 127, 128, 254, 255]
  | "u16" => [0, 1, 2, 32767, 32768, 65534, 65535]
  | "u32" => [0, 1, 2, 2147483647, 2147483648, 4294967294, 4294967295]
  | "u64" => [0, 1, 2, 63, 64, 9223372036854775807, 9223372036854775808, 18446744073709551614, 18446744073709551615]
  | _ => []

def cartesianBounded (limit : Nat) : List (List UInt64) → List (List UInt64)
  | [] => [[]]
  | xs :: rest =>
    let tails := cartesianBounded limit rest
    let combined := xs.flatMap fun x => tails.map fun t => x :: t
    combined.take limit

def checkPropertyWitness
    (candBundle ruleBundle : EvidenceBundle)
    (subjectSel ruleSel : String)
    (paramTypes : List String)
    (resultType : String)
    (maxCases : Nat := 256) : Option WitnessRecord :=
  match Decode.findDefinition ruleBundle ruleSel >>= fun evR =>
      validateDefinition evR ruleSel (paramTypes ++ [resultType]) "bool" with
  | .error e =>
    some {
      kind := "unsupported"
      selector := ruleSel
      inputs := []
      outcome := "validation_error"
      value := none
      detail := e
    }
  | .ok vbR =>
    match Decode.findDefinition candBundle subjectSel >>= fun evS =>
        validateDefinition evS subjectSel paramTypes resultType with
    | .error e =>
      some {
        kind := "unsupported"
        selector := subjectSel
        inputs := []
        outcome := "validation_error"
        value := none
        detail := e
      }
    | .ok vbS =>
      let inputCases := cartesianBounded maxCases (paramTypes.map typeDomainValues)
      let resVals := typeDomainValues resultType
      -- First check rule totality on boundary inputs and candidate results.
      let ruleFault :=
        inputCases.findSome? fun args =>
          resVals.findSome? fun r =>
            let outR := evalValid vbR (args ++ [r])
            match outR with
            | .returned [b] =>
              if b == 0 || b == 1 then none
              else some {
                kind := "disproved"
                selector := ruleSel
                inputs := args ++ [r]
                outcome := outcomeTag outR
                value := some b
                detail := s!"rule returned non-boolean word {b.toNat}"
              }
            | _ =>
              some {
                kind := "disproved"
                selector := ruleSel
                inputs := args ++ [r]
                outcome := outcomeTag outR
                value := none
                detail := s!"rule did not return normally: {reprStr outR}"
              }
      match ruleFault with
      | some w => some w
      | none =>
        inputCases.findSome? fun args =>
          let outS := evalValid vbS args
          match outS with
          | .returned [res] =>
            let outR := evalValid vbR (args ++ [res])
            match outR with
            | .returned [1] => none
            | _ =>
              some {
                kind := "disproved"
                selector := subjectSel
                inputs := args
                outcome := outcomeTag outS
                value := some res
                detail := s!"subject returned {res.toNat}, rule `{ruleSel}` returned {reprStr outR}"
              }
          | _ =>
            some {
              kind := "disproved"
              selector := subjectSel
              inputs := args
              outcome := outcomeTag outS
              value := none
              detail := s!"subject failed with {reprStr outS}"
            }

end ExecutableProperty
end CheckedIR
