import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval
import CheckedIR.Spec
import CheckedIR.EvidenceData
import CheckedIR.Witness

namespace CheckedIR
namespace PowerOfTwoWitness

open CheckedIR Spec

def isCounterexample (vb : ValidScalarBody) (x : UInt64) : Bool :=
  match evalValid vb [x] with
  | .returned [r] => !checkBoolFor (checkPowerOfTwo64 x.toNat) r
  | _ => true

theorem isCounterexample_sound (vb : ValidScalarBody) (x : UInt64)
    (h : isCounterexample vb x = true) :
    ¬ (∃ r, evalValid vb [x] = .returned [r] ∧ boolFor (powerOfTwo64 x.toNat) r) := by
  intro ⟨r, heval, hbool⟩
  unfold isCounterexample at h
  rw [heval] at h
  dsimp only at h
  have hfalse : checkBoolFor (checkPowerOfTwo64 x.toNat) r = false := by
    cases hc : checkBoolFor (checkPowerOfTwo64 x.toNat) r
    · rfl
    · rw [hc] at h; cases h
  exact checkPowerOfTwo64_false_imp_not x.toNat r hfalse hbool

/-- Zero, the maximum and every power of two with both neighbours. -/
private def boundaryInputs : List UInt64 :=
  [0, UInt64.ofNat (2 ^ 64 - 1)] ++
    (List.range 64).flatMap fun k =>
      [UInt64.ofNat (2 ^ k), UInt64.ofNat (2 ^ k - 1), UInt64.ofNat (2 ^ k + 1)]

open Lean Elab Command in
run_cmd do
  let sel := "member.is_power_of_two"
  let mut witness : Option WitnessRecord := none
  match Decode.findDefinition EvidenceData.bundle sel >>= fun ev =>
      validateDefinition ev sel ["u64"] "bool" with
  | .error e =>
    witness := some { kind := "unsupported", selector := sel, inputs := [], outcome := "validation_error",
                      value := none, detail := e }
  | .ok vb =>
    for x in boundaryInputs do
      if witness.isNone && isCounterexample vb x then
        let expected : Nat := if checkPowerOfTwo64 x.toNat then 1 else 0
        let out := evalValid vb [x]
        witness := some {
          kind := "disproved"
          selector := sel
          inputs := [x]
          outcome := outcomeTag out
          value := match out with | .returned [r] => some r | _ => none
          detail := s!"x={x.toNat} expected {expected}, compiled body produced {reprStr out}"
        }
  match witness with
  | some rec => logInfo m!"witness_json: {rec.toJson}"
  | none => logInfo m!"witness_json: null"

end PowerOfTwoWitness
end CheckedIR
