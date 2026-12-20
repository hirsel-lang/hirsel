import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval
import CheckedIR.Spec
import CheckedIR.SequenceRule
import CheckedIR.EvidenceData
import CheckedIR.Witness

namespace CheckedIR
namespace StoreSequenceWitness

open CheckedIR Spec Sequence

/-- The rule's verdict on the rewrite the arguments describe; `single` is the schema count's
compiled boolean, so a schema count of 1 stands for `single = 1` and 0 for any other. -/
def accepts (args : List UInt64) : Bool :=
  match args with
  | [source, origin, counter, target, first, retained, initial, single] =>
    decide (permitted ⟨source.toNat, origin.toNat, counter.toNat⟩
      ⟨⟨target.toNat, first.toNat, retained.toNat⟩, initial.toNat, if single = 1 then 1 else 0⟩)
  | _ => false

def isCounterexample (vb : ValidScalarBody) (args : List UInt64) : Bool :=
  match evalValid vb args with
  | .returned [r] => !checkBoolFor (accepts args) r
  | _ => true

theorem isCounterexample_sound (vb : ValidScalarBody) (args : List UInt64)
    (h : isCounterexample vb args = true) :
    ¬ (∃ r, evalValid vb args = .returned [r] ∧ boolFor (accepts args = true) r) := by
  intro ⟨r, heval, hbool⟩
  unfold isCounterexample at h
  rw [heval] at h
  unfold checkBoolFor at h
  rcases hbool with ⟨hp, hr⟩ | ⟨hp, hr⟩
  · simp [hp, hr] at h
  · simp [hp, hr] at h

/-- An accepted rewrite and each single-guard refusal of it, with the target limit's edges. -/
private def boundaryInputs : List (List UInt64) :=
  let base : List UInt64 := [2, 1, 3, 5, 1, 3, 5, 1]
  let set (i : Nat) (x : UInt64) := base.set i x
  [base, set 0 0, set 0 5, set 1 0, set 1 3, set 2 0, set 2 5, set 2 2, set 2 1,
    set 3 4, set 3 4294967294, set 3 4294967295, set 4 2, set 5 1, set 7 0]

open Lean Elab Command in
run_cmd do
  let sel := "transfer.sequence_successor"
  let mut witness : Option WitnessRecord := none
  match Decode.findDefinition EvidenceData.bundle sel >>= fun ev =>
      validateDefinition ev sel ["u32", "u32", "u32", "u32", "u32", "u32", "u32", "bool"] "bool" with
  | .error e =>
    witness := some { kind := "unsupported", selector := sel, inputs := [], outcome := "validation_error",
                      value := none, detail := e }
  | .ok vb =>
    for args in boundaryInputs do
      if witness.isNone && isCounterexample vb args then
        let out := evalValid vb args
        witness := some {
          kind := "disproved"
          selector := sel
          inputs := args
          outcome := outcomeTag out
          value := match out with | .returned [r] => some r | _ => none
          detail := s!"args={args.map UInt64.toNat} expected {if accepts args then 1 else 0}, compiled body produced {reprStr out}"
        }
  match witness with
  | some rec => logInfo m!"witness_json: {rec.toJson}"
  | none => logInfo m!"witness_json: null"

end StoreSequenceWitness
end CheckedIR
