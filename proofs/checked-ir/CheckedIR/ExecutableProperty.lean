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
  simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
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
  simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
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
  simp only [Sym.binOk, Sym.cmpHold]
  uint64_bounds
  simp only [IntTy.unsignedMax, IntTy.width, beq_iff_eq, bne_iff_ne, Bool.not_eq_true',
    Sym.decide_any_eq_true, Sym.decide_any_eq_false, ← UInt64.toNat_inj, UInt64.toNat_ofNat',
    UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt, Nat.reducePow, ne_eq, UInt64.reduceToNat] at *
  repeat' sym_split
  all_goals prop_subject_leaf $h))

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
