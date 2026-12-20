import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval
import CheckedIR.Spec
import CheckedIR.SequenceRule
import CheckedIR.EvidenceData

/-!
All-input proof that Store's compiled `transfer.sequence_successor` decides `Sequence.publish`
for one rewrite. The proof evaluates the exported body path by path, splitting on each branch
condition as the body reaches it, so it follows whatever guard order the compiler emitted.
-/

namespace CheckedIR
namespace StoreSequence

open Spec Sequence

def selector : String := "transfer.sequence_successor"

def params : List String := ["u32", "u32", "u32", "u32", "u32", "u32", "u32", "bool"]

def decoded : Except String ValidScalarBody :=
  match Decode.findDefinition EvidenceData.bundle selector with
  | .ok ev => validateDefinition ev selector params "bool"
  | .error e => .error e

private def emptyBody : Body :=
  { taskBase := 0, values := 0, sites := [], origins := [], raises := [],
    addresses := [], steps := [], blocks := [], insts := [], calls := [],
    edges := [], arms := [], pool := [], args := [], spelling := "" }

private def body : Body :=
  match EvidenceData.bundle.definitions.find? (fun d => d.selector == "transfer.sequence_successor") with
  | some d => d.body
  | none => emptyBody

theorem valid : ∃ vb, decoded = .ok vb := by
  have hf : decoded.isOk = true := by decide +kernel
  cases h : decoded with
  | ok vb => exact ⟨vb, rfl⟩
  | error e => rw [h] at hf; cases hf

/-- The validated body is `body`, reads three frame arguments and fits in fuel 64. -/
private def framedShape : Except String ValidScalarBody → Bool
  | .ok x => decide (x.body = body ∧ x.extra = 3 ∧ x.entryRank + 1 ≤ 64)
  | .error _ => false

private theorem decided : framedShape decoded = true := by
  decide +kernel

private theorem evalValid_body {vb : ValidScalarBody} (h : decoded = .ok vb) (args : List UInt64) :
    evalValid vb args = evalBody body 64 args 3 := by
  have hc := decided
  rw [h] at hc
  obtain ⟨hb, hx, hfuel⟩ := of_decide_eq_true hc
  rw [evalValid_eq_fuel vb args 64 hfuel, hb, hx]

private theorem bit_bne_zero (p : Prop) [Decidable p] :
    ((if p then (1 : UInt64) else 0) != 0) = decide p := by
  by_cases h : p <;> simp [h]

open Lean Meta Elab Tactic in
/-- Case-splits on the first branch condition in the goal that mentions no bound variable. -/
local elab "split_condition" : tactic => withMainContext do
  let goal ← instantiateMVars (← getMainTarget)
  let some e := goal.find? fun e => e.isAppOfArity ``ite 5 && !(e.getArg! 1).hasLooseBVars
    | throwError "no closed branch condition"
  let cond ← Term.exprToSyntax (e.getArg! 1)
  evalTactic (← `(tactic| by_cases _h : $cond))

/-- One evaluation step: run the current block's instructions and resolve its edge. -/
local macro "eval_simp" : tactic => `(tactic|
  simp (config := {decide := true}) only [*, stepInsts, stepInst, frameField, framePointer,
    evalUnsignedCompare, takeEdge, evalList, Env.bindMany, Env.set, sliceList, List.drop,
    List.take, List.getElem?_cons_zero, List.getElem?_cons_succ, Option.bind_eq_bind,
    Option.bind_some, Option.bind_none, List.length, ite_true, ite_false, IntTy.isSigned,
    registerParams, beq_self_eq_true, bit_bne_zero, decide_eq_true_eq, bne_iff_ne, beq_iff_eq,
    ne_eq, not_false_eq_true, Bool.false_eq_true])

/-- The boolean the compiled body must return, kept opaque while the body is evaluated. -/
private def expected (source origin counter target first retained initial : UInt32)
    (schemas : Nat) : UInt64 :=
  if permitted ⟨source.toNat, origin.toNat, counter.toNat⟩
      ⟨⟨target.toNat, first.toNat, retained.toNat⟩, initial.toNat, schemas⟩ then 1 else 0

private theorem u32_lt (a : UInt32) : a.toNat < 2 ^ 32 := a.toNat_lt

set_option maxHeartbeats 4000000 in
set_option maxRecDepth 100000 in
private theorem eval (source origin counter target first retained initial : UInt32) (schemas : Nat) :
    evalBody body 64 [source.toUInt64, origin.toUInt64, counter.toUInt64, target.toUInt64,
      first.toUInt64, retained.toUInt64, initial.toUInt64, if schemas = 1 then 1 else 0] 3 =
      .returned [expected source origin counter target first retained initial schemas] := by
  simp only [body, EvidenceData.bundle, List.find?]
  unfold evalBody
  eval_simp
  repeat' (first
    | (split_condition <;> eval_simp)
    | (unfold evalBlock; eval_simp))
  all_goals
    have := u32_lt source; have := u32_lt origin; have := u32_lt counter
    have := u32_lt target; have := u32_lt first; have := u32_lt retained; have := u32_lt initial
    simp only [expected, permitted, Outcome.returned.injEq, List.cons.injEq, and_true]
    simp_all only [UInt64.lt_iff_toNat_lt, UInt64.le_iff_toNat_le, ← UInt64.toNat_inj,
      UInt32.toNat_toUInt64, UInt64.toNat_ofNat, Nat.reducePow, Nat.reduceMod, Nat.reduceSub]
    repeat' split
    all_goals first | rfl | (exfalso; omega) | (simp_all; done) | (exfalso; simp_all; omega)

theorem spec (source origin counter target first retained initial : UInt32) (schemas : Nat) :
    ∃ vb r, decoded = .ok vb ∧
      evalValid vb [source.toUInt64, origin.toUInt64, counter.toUInt64, target.toUInt64,
        first.toUInt64, retained.toUInt64, initial.toUInt64, if schemas = 1 then 1 else 0] =
        .returned [r] ∧
      boolFor (publish ⟨source.toNat, origin.toNat, counter.toNat⟩
          [⟨⟨target.toNat, first.toNat, retained.toNat⟩, initial.toNat, schemas⟩] =
        some ⟨target.toNat, first.toNat, retained.toNat⟩) r := by
  obtain ⟨vb, hvb⟩ := valid
  refine ⟨vb, expected source origin counter target first retained initial schemas, hvb, ?_, ?_⟩
  · rw [evalValid_body hvb, eval]
  · unfold boolFor expected
    rw [publish_one]
    by_cases h : permitted ⟨source.toNat, origin.toNat, counter.toNat⟩
        ⟨⟨target.toNat, first.toNat, retained.toNat⟩, initial.toNat, schemas⟩
    · exact .inl ⟨h, by simp [h]⟩
    · exact .inr ⟨h, by simp [h]⟩

end StoreSequence
end CheckedIR
