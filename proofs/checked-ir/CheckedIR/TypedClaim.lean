import CheckedIR.Spec

/-!
The pinned statements of every registered claim. A build proves one of them of its
own evidence bundle. This module imports no build evidence, so its export is the
shared base every build and every claim reuses; a new claim adds its predicate here
and its name to the base roots in `contracts.json`.
-/

namespace CheckedIR

open Spec

/-- `hirsel.claim.liveness.bitmap.v2`, proved as `CheckedIR.fileProof`. -/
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

/-- `hirsel.claim.member.power_of_two.v1`, proved as `CheckedIR.powerOfTwoProof`:
`member.is_power_of_two x` returns true iff `x = 2 ^ k` for some `0 ≤ k < 64`. -/
def PowerOfTwoTyped (b : EvidenceBundle) : Prop :=
  ∀ (x : UInt64), ∃ ev vb r,
    Decode.findDefinition b "member.is_power_of_two" = .ok ev ∧
    validateDefinition ev "member.is_power_of_two" ["u64"] "bool" = .ok vb ∧
    evalValid vb [x] = .returned [r] ∧
    boolFor (powerOfTwo64 x.toNat) r

end CheckedIR
