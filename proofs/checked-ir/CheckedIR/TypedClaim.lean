import CheckedIR.Spec

/-!
The pinned statement of `hirsel.claim.liveness.bitmap.v2`. A build proves
`RequiredTyped` of its own evidence bundle as `CheckedIR.fileProof`. This module
imports no build evidence, so its export is the shared base every build reuses.
-/

namespace CheckedIR

open Spec

def RequiredTyped (b : EvidenceBundle) : Prop :=
  (∀ (vb : ValidScalarBody) (args : List UInt64), evalValid vb args ≠ .outOfFuel) ∧
  (∀ (n : UInt64), ∃ ev vb w,
      Decode.findDefinition b "liveness.words_for" = .ok ev ∧
      validateDefinition ev "liveness.words_for" ["u64"] "u64" = .ok vb ∧
      evalValid vb [n] = .returned [w] ∧
      minimumWords n.toNat w.toNat) ∧
  (∀ (n w : UInt64) (_hw : minimumWords n.toNat w.toNat), ∃ ev vb mask,
      Decode.findDefinition b "liveness.tail_mask" = .ok ev ∧
      validateDefinition ev "liveness.tail_mask" ["u64", "u64"] "u64" = .ok vb ∧
      evalValid vb [n, w] = .returned [mask] ∧
      exactTailMask n.toNat w.toNat mask) ∧
  (∀ (n : UInt64), ∃ evW evT vbW vbT w mask,
      Decode.findDefinition b "liveness.words_for" = .ok evW ∧
      validateDefinition evW "liveness.words_for" ["u64"] "u64" = .ok vbW ∧
      Decode.findDefinition b "liveness.tail_mask" = .ok evT ∧
      validateDefinition evT "liveness.tail_mask" ["u64", "u64"] "u64" = .ok vbT ∧
      evalValid vbW [n] = .returned [w] ∧
      evalValid vbT [n, w] = .returned [mask] ∧
      minimumWords n.toNat w.toNat ∧
      exactTailMask n.toNat w.toNat mask)

end CheckedIR
