import Lean.Elab.Command
import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval
import CheckedIR.Spec
import CheckedIR.EvidenceData

namespace CheckedIR
namespace WitnessCheck

open CheckedIR Spec

def isWordsForCounterexample (vb : ValidScalarBody) (n : UInt64) : Bool :=
  match evalValid vb [n] with
  | .returned [w] => !checkMinimumWords n.toNat w.toNat
  | _ => true

theorem isWordsForCounterexample_sound (vb : ValidScalarBody) (n : UInt64)
    (h : isWordsForCounterexample vb n = true) :
    ¬ (∃ w, evalValid vb [n] = .returned [w] ∧ minimumWords n.toNat w.toNat) := by
  intro ⟨w, heval, hmin⟩
  unfold isWordsForCounterexample at h
  rw [heval] at h
  dsimp only at h
  have hfalse : checkMinimumWords n.toNat w.toNat = false := by
    cases hc : checkMinimumWords n.toNat w.toNat
    · rfl
    · rw [hc] at h; cases h
  exact checkMinimumWords_false_imp_not n.toNat w.toNat hfalse hmin

def isTailMaskCounterexample (vb : ValidScalarBody) (n w : UInt64) : Bool :=
  match evalValid vb [n, w] with
  | .returned [mask] => !checkExactTailMask n.toNat w.toNat mask
  | _ => true

theorem isTailMaskCounterexample_sound (vb : ValidScalarBody) (n w : UInt64)
    (h : isTailMaskCounterexample vb n w = true) :
    ¬ (∃ mask, evalValid vb [n, w] = .returned [mask] ∧ exactTailMask n.toNat w.toNat mask) := by
  intro ⟨mask, heval, hmask⟩
  unfold isTailMaskCounterexample at h
  rw [heval] at h
  dsimp only at h
  have hfalse : checkExactTailMask n.toNat w.toNat mask = false := by
    cases hc : checkExactTailMask n.toNat w.toNat mask
    · rfl
    · rw [hc] at h; cases h
  exact checkExactTailMask_false_imp_not n.toNat w.toNat mask hfalse hmask

structure WitnessRecord where
  kind : String
  selector : String
  inputs : List UInt64
  outcome : String
  value : Option UInt64
  detail : String
  deriving Repr

private def jsonEscape (s : String) : String :=
  s.foldl (fun acc c =>
    match c with
    | '"' => acc ++ "\\\""
    | '\\' => acc ++ "\\\\"
    | '\n' => acc ++ "\\n"
    | '\r' => acc ++ "\\r"
    | '\t' => acc ++ "\\t"
    | _ => acc.push c) ""

private def jsonQuote (s : String) : String :=
  "\"" ++ jsonEscape s ++ "\""

private def jsonUInt64List (xs : List UInt64) : String :=
  "[" ++ String.intercalate "," (xs.map fun x => toString x.toNat) ++ "]"

private def jsonOptUInt64 : Option UInt64 → String
  | some v => toString v.toNat
  | none => "null"

def WitnessRecord.toJson (w : WitnessRecord) : String :=
  "{" ++
  "\"kind\":" ++ jsonQuote w.kind ++ "," ++
  "\"selector\":" ++ jsonQuote w.selector ++ "," ++
  "\"inputs\":" ++ jsonUInt64List w.inputs ++ "," ++
  "\"outcome\":" ++ jsonQuote w.outcome ++ "," ++
  "\"value\":" ++ jsonOptUInt64 w.value ++ "," ++
  "\"detail\":" ++ jsonQuote w.detail ++
  "}"

private def outcomeTag : Outcome → String
  | .returned _ => "returned"
  | .failed _ => "failed"
  | .unreachable => "unreachable"
  | .unsupported _ => "unsupported"
  | .outOfFuel => "out_of_fuel"

private def boundaryNames : List UInt64 :=
  [0, 1, 2, 63, 64, 65, 127, 128, 129, UInt64.ofNat (2 ^ 64 - 1)]

private def expectedWordsNat (n : Nat) : Nat :=
  if n == 0 then 1 else (n + 63) / 64

private def firstBadBit (n w : Nat) (mask : UInt64) : Option (Nat × Bool × Bool) :=
  (List.range 64).findSome? fun i =>
    let actual := ((mask.toNat >>> i) &&& 1) == 1
    let expected := decide (64 * (w - 1) + i < n)
    if actual != expected then some (i, expected, actual) else none

open Lean Elab Command in
run_cmd do
  let b := EvidenceData.bundle
  let mut witness : Option WitnessRecord := none
  match Decode.findDefinition b "liveness.words_for" >>= fun ev =>
      validateDefinition ev "liveness.words_for" ["u64"] "u64" with
  | .error e =>
    witness := some {
      kind := "unsupported"
      selector := "liveness.words_for"
      inputs := []
      outcome := "validation_error"
      value := none
      detail := e
    }
  | .ok vbW =>
    for n in boundaryNames do
      if witness.isNone && isWordsForCounterexample vbW n then
        let exp := expectedWordsNat n.toNat
        let out := evalValid vbW [n]
        match out with
        | .returned [w] =>
          witness := some {
            kind := "disproved"
            selector := "liveness.words_for"
            inputs := [n]
            outcome := "returned"
            value := some w
            detail := s!"names={n.toNat} expected {exp} words, compiled body returned {w.toNat}"
          }
        | _ =>
          witness := some {
            kind := "disproved"
            selector := "liveness.words_for"
            inputs := [n]
            outcome := outcomeTag out
            value := none
            detail := s!"names={n.toNat} expected {exp} words, compiled body produced {reprStr out}"
          }
  if witness.isNone then
    match Decode.findDefinition b "liveness.tail_mask" >>= fun ev =>
        validateDefinition ev "liveness.tail_mask" ["u64", "u64"] "u64" with
    | .error e =>
      witness := some {
        kind := "unsupported"
        selector := "liveness.tail_mask"
        inputs := []
        outcome := "validation_error"
        value := none
        detail := e
      }
    | .ok vbT =>
      for n in boundaryNames do
        if witness.isNone then
          let expW := expectedWordsNat n.toNat
          let w := UInt64.ofNat expW
          if isTailMaskCounterexample vbT n w then
            let out := evalValid vbT [n, w]
            match out with
            | .returned [mask] =>
              let detail :=
                match firstBadBit n.toNat expW mask with
                | some (bit, expB, _) =>
                  let expNum : Nat := if expB then 1 else 0
                  s!"names={n.toNat} words={expW} bit {bit} expected {expNum}, compiled tail_mask returned {mask.toNat}"
                | none =>
                  s!"names={n.toNat} words={expW} tail_mask mismatch {mask.toNat}"
              witness := some {
                kind := "disproved"
                selector := "liveness.tail_mask"
                inputs := [n, w]
                outcome := "returned"
                value := some mask
                detail := detail
              }
            | _ =>
              witness := some {
                kind := "disproved"
                selector := "liveness.tail_mask"
                inputs := [n, w]
                outcome := outcomeTag out
                value := none
                detail := s!"names={n.toNat} words={expW} compiled body produced {reprStr out}"
              }
  match witness with
  | some rec =>
    logInfo m!"witness_json: {rec.toJson}"
  | none =>
    logInfo m!"witness_json: null"

end WitnessCheck
end CheckedIR
