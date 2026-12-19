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
  let mut foundDisproof := false
  let mut foundUnsupported := false
  match Decode.findDefinition b "liveness.words_for" >>= fun ev =>
      validateDefinition ev "liveness.words_for" ["u64"] "u64" with
  | .error e =>
    foundUnsupported := true
    logInfo m!"witness: unsupported liveness.words_for detail={e}"
  | .ok vbW =>
    for n in boundaryNames do
      if !foundDisproof && isWordsForCounterexample vbW n then
        foundDisproof := true
        let exp := expectedWordsNat n.toNat
        match evalValid vbW [n] with
        | .returned [w] =>
          logInfo m!"witness: disproved liveness.words_for names={n.toNat} expected={exp} actual={w.toNat} detail=names={n.toNat} expected {exp} words, compiled body returned {w.toNat}"
        | out =>
          logInfo m!"witness: disproved liveness.words_for names={n.toNat} expected={exp} outcome={reprStr out} detail=names={n.toNat} expected {exp} words, compiled body produced {reprStr out}"
  match Decode.findDefinition b "liveness.tail_mask" >>= fun ev =>
      validateDefinition ev "liveness.tail_mask" ["u64", "u64"] "u64" with
  | .error e =>
    foundUnsupported := true
    logInfo m!"witness: unsupported liveness.tail_mask detail={e}"
  | .ok vbT =>
    for n in boundaryNames do
      if !foundDisproof then
        let expW := expectedWordsNat n.toNat
        let w := UInt64.ofNat expW
        if isTailMaskCounterexample vbT n w then
          foundDisproof := true
          match evalValid vbT [n, w] with
          | .returned [mask] =>
            match firstBadBit n.toNat expW mask with
            | some (bit, expB, actB) =>
              let expNum : Nat := if expB then 1 else 0
              let actNum : Nat := if actB then 1 else 0
              logInfo m!"witness: disproved liveness.tail_mask names={n.toNat} words={expW} bit={bit} expected_bit={expNum} actual_bit={actNum} actual_mask={mask.toNat} detail=names={n.toNat} words={expW} bit {bit} expected {expNum}, compiled tail_mask returned {mask.toNat}"
            | none =>
              logInfo m!"witness: disproved liveness.tail_mask names={n.toNat} words={expW} actual_mask={mask.toNat} detail=names={n.toNat} words={expW} tail_mask mismatch {mask.toNat}"
          | out =>
            logInfo m!"witness: disproved liveness.tail_mask names={n.toNat} words={expW} outcome={reprStr out} detail=names={n.toNat} words={expW} compiled body produced {reprStr out}"
  if !foundDisproof && !foundUnsupported then
    logInfo m!"witness: none"

end WitnessCheck
end CheckedIR
