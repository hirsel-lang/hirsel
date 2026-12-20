import Lean.Elab.Command
import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval
import CheckedIR.Spec
import CheckedIR.EvidenceData
import CheckedIR.Witness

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
