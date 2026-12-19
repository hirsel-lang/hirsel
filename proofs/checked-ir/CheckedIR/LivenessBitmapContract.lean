import Lean.Elab.Command
import CheckedIR.LivenessBitmap

/-!
Independent statement and axiom audit for `hirsel.claim.liveness.bitmap.v1`.
Each `example` restates the full required contract directly in terms of
`EvidenceData.bundle`, `Decode.findDefinition`, `validateDefinition`,
`evalValid`, `minimumWords`, and `exactTailMask`. Weakening or omitting any
obligation fails `lake --no-cache --wfail build`.
-/

namespace CheckedIR
namespace LivenessBitmapContract

open CheckedIR Spec LivenessBitmap

private theorem find_and_validate_of_wordsFor {vb : ValidScalarBody}
    (h : wordsForDecoded = .ok vb) :
    ∃ ev, Decode.findDefinition EvidenceData.bundle "liveness.words_for" = .ok ev ∧
      validateDefinition ev "liveness.words_for" ["u64"] "u64" = .ok vb := by
  unfold wordsForDecoded at h
  cases hf : Decode.findDefinition EvidenceData.bundle "liveness.words_for" with
  | error e => rw [hf] at h; cases h
  | ok ev => rw [hf] at h; exact ⟨ev, rfl, h⟩

private theorem find_and_validate_of_tailMask {vb : ValidScalarBody}
    (h : tailMaskDecoded = .ok vb) :
    ∃ ev, Decode.findDefinition EvidenceData.bundle "liveness.tail_mask" = .ok ev ∧
      validateDefinition ev "liveness.tail_mask" ["u64", "u64"] "u64" = .ok vb := by
  unfold tailMaskDecoded at h
  cases hf : Decode.findDefinition EvidenceData.bundle "liveness.tail_mask" with
  | error e => rw [hf] at h; cases h
  | ok ev => rw [hf] at h; exact ⟨ev, rfl, h⟩

example :
    EvidenceData.bundle.format = "hirsel.evidence.v1" ∧
    EvidenceData.bundle.backend = "direct" ∧
    EvidenceData.bundle.build.mode = "standalone" ∧
    EvidenceData.bundle.build.imageSha256 = EvidenceData.expectedImageSha256 ∧
    EvidenceData.bundle.build.sourcesSha256 = EvidenceData.expectedSourcesSha256 ∧
    EvidenceData.bundle.build.shellSha256 = EvidenceData.expectedShellSha256 := by
  have h := provenance_ok
  unfold provenanceMatches at h
  simp only [Bool.and_eq_true, beq_iff_eq] at h
  exact ⟨h.1.1.1.1.1, h.1.1.1.1.2, h.1.1.1.2, h.1.1.2, h.1.2, h.2⟩

example (vb : ValidScalarBody) (args : List UInt64) :
    evalValid vb args ≠ .outOfFuel :=
  evalValid_ne_outOfFuel vb args

example (n : UInt64) :
    ∃ ev vb w,
      Decode.findDefinition EvidenceData.bundle "liveness.words_for" = .ok ev ∧
      validateDefinition ev "liveness.words_for" ["u64"] "u64" = .ok vb ∧
      evalValid vb [n] = .returned [w] ∧
      minimumWords n.toNat w.toNat := by
  obtain ⟨vb, w, hvb, heval, hmin⟩ := words_for_spec n
  obtain ⟨ev, hf, hv⟩ := find_and_validate_of_wordsFor hvb
  exact ⟨ev, vb, w, hf, hv, heval, hmin⟩

example (n w : UInt64) (hw : minimumWords n.toNat w.toNat) :
    ∃ ev vb mask,
      Decode.findDefinition EvidenceData.bundle "liveness.tail_mask" = .ok ev ∧
      validateDefinition ev "liveness.tail_mask" ["u64", "u64"] "u64" = .ok vb ∧
      evalValid vb [n, w] = .returned [mask] ∧
      exactTailMask n.toNat w.toNat mask := by
  obtain ⟨vb, mask, hvb, heval, hmask⟩ := tail_mask_spec n w hw
  obtain ⟨ev, hf, hv⟩ := find_and_validate_of_tailMask hvb
  exact ⟨ev, vb, mask, hf, hv, heval, hmask⟩

example (n : UInt64) :
    ∃ evW evT vbW vbT w mask,
      Decode.findDefinition EvidenceData.bundle "liveness.words_for" = .ok evW ∧
      validateDefinition evW "liveness.words_for" ["u64"] "u64" = .ok vbW ∧
      Decode.findDefinition EvidenceData.bundle "liveness.tail_mask" = .ok evT ∧
      validateDefinition evT "liveness.tail_mask" ["u64", "u64"] "u64" = .ok vbT ∧
      evalValid vbW [n] = .returned [w] ∧
      evalValid vbT [n, w] = .returned [mask] ∧
      minimumWords n.toNat w.toNat ∧
      exactTailMask n.toNat w.toNat mask := by
  obtain ⟨vbW, vbT, w, mask, hvbW, hvbT, hevalW, hevalT, hmin, hmask⟩ :=
    liveness_bitmap_composed n
  obtain ⟨evW, hfW, hvW⟩ := find_and_validate_of_wordsFor hvbW
  obtain ⟨evT, hfT, hvT⟩ := find_and_validate_of_tailMask hvbT
  exact ⟨evW, evT, vbW, vbT, w, mask, hfW, hvW, hfT, hvT, hevalW, hevalT, hmin, hmask⟩

open Lean in
run_cmd do
  let allowed := #[`propext, `Classical.choice, `Quot.sound]
  let env ← getEnv
  let mut seen : Array Name := #[]
  let mut theorems : Nat := 0
  for (name, info) in env.constants.toList do
    let some module := env.getModuleIdxFor? name | continue
    if [`Init, `Std, `Lean, `Lake].contains (env.header.moduleNames[module]!).getRoot then continue
    if let .thmInfo _ := info then
      theorems := theorems + 1
      for axiomName in ← collectAxioms name do
        unless allowed.contains axiomName do
          throwError "{name} depends on unexpected axiom {axiomName}"
        unless seen.contains axiomName do
          seen := seen.push axiomName
  if theorems == 0 then
    throwError "the axiom audit found no theorem"
  logInfo m!"axiom audit: {theorems} theorems depend on axioms: {seen.qsort Name.lt}"

end LivenessBitmapContract
end CheckedIR
