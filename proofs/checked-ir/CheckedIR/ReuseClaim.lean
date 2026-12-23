import CheckedIR.AxiomAudit
import CheckedIR.Decode
import CheckedIR.Reuse

/-!
What a consumer may conclude from a proof about one evidence bundle, a piece of evidence and an
image. The offline verifier compares the evidence byte for byte with the bundle the theorem names
and then checks the image. Here the evidence is what `Decode.decodeEvidence` reads, so this is the
weaker comparison, and every refusal below holds for the verifier too.
-/

namespace CheckedIR.Reuse

variable {Image : Type}

/-- The length and SHA-256 of an image. -/
structure Measure (Image : Type) where
  bytes : Image → Nat
  sha256 : Image → String

/-- `b` names `img` as the image it was exported from. -/
def Names (m : Measure Image) (b : EvidenceBundle) (img : Image) : Prop :=
  b.build.imageBytes = m.bytes img ∧ b.build.imageSha256 = m.sha256 img

instance (m : Measure Image) (b : EvidenceBundle) (img : Image) : Decidable (Names m b img) :=
  inferInstanceAs (Decidable (_ ∧ _))

/-- Check evidence `raw` and `img` against the bundle a theorem is about. -/
def accept (m : Measure Image) (claim : EvidenceBundle) (raw : String) (img : Image) :
    Except String Unit := do
  let b ← Decode.decodeEvidence raw
  if b ≠ claim then
    .error "the evidence is not the bundle the proof is about"
  else if ¬ Names m b img then
    .error "the image is not the one the evidence names"
  else
    .ok ()

theorem accept_iff {m : Measure Image} {claim : EvidenceBundle} {raw : String} {img : Image} :
    accept m claim raw img = .ok () ↔
      Decode.decodeEvidence raw = .ok claim ∧ Names m claim img := by
  unfold accept
  cases Decode.decodeEvidence raw with
  | error e => simp [bind, Except.bind]
  | ok b =>
    by_cases same : b = claim
    · subst same
      by_cases names : Names m b img <;> simp [bind, Except.bind, names]
    · simp [bind, Except.bind, same]

/-- What was proved of the claim's bundle holds of the evidence in hand, about this image. -/
theorem accepted_holds {m : Measure Image} {claim : EvidenceBundle} {raw : String} {img : Image}
    {P : EvidenceBundle → Prop} (proof : P claim) (ok : accept m claim raw img = .ok ()) :
    ∃ b, Decode.decodeEvidence raw = .ok b ∧ P b ∧ Names m b img :=
  ⟨claim, (accept_iff.mp ok).1, proof, (accept_iff.mp ok).2⟩

/-- Evidence from one build beside the image of another is refused, whatever claim is made. -/
theorem other_image_refused {m : Measure Image} {b claim : EvidenceBundle} {raw : String}
    {built other : Image} (decoded : Decode.decodeEvidence raw = .ok b) (from_ : Names m b built)
    (differ : m.bytes built ≠ m.bytes other ∨ m.sha256 built ≠ m.sha256 other) :
    accept m claim raw other ≠ .ok () := by
  intro ok
  obtain ⟨same, names⟩ := accept_iff.mp ok
  rw [decoded] at same
  cases same
  rcases differ with h | h
  · exact h (from_.1.symm.trans names.1)
  · exact h (from_.2.symm.trans names.2)

/-- Evidence from another build is refused even when both builds made the same image. -/
theorem other_bundle_refused {m : Measure Image} {b claim : EvidenceBundle} {raw : String}
    {img : Image} (decoded : Decode.decodeEvidence raw = .ok b) (differ : b ≠ claim) :
    accept m claim raw img ≠ .ok () := by
  intro ok
  have same := (accept_iff.mp ok).1
  rw [decoded] at same
  exact differ (Except.ok.inj same)

/-- How a build was linked and how much of it was reused are part of what a claim is about. -/
theorem other_reuse_refused {m : Measure Image} {b claim : EvidenceBundle} {raw : String}
    {img : Image} (decoded : Decode.decodeEvidence raw = .ok b)
    (differ : b.build.relink ≠ claim.build.relink ∨ b.build.compiled ≠ claim.build.compiled ∨
      b.build.reused ≠ claim.build.reused ∨
      b.definitions.map (·.reused) ≠ claim.definitions.map (·.reused)) :
    accept m claim raw img ≠ .ok () := by
  refine other_bundle_refused decoded ?_
  rintro rfl
  simp at differ

/-- A saved acceptance may be used again for the same evidence and an image that measures the
same, and for nothing less. -/
theorem acceptance_reused {m : Measure Image} {claim : EvidenceBundle} {raw : String}
    {img again : Image} (ok : accept m claim raw img = .ok ()) :
    accept m claim raw again = .ok () ↔
      m.bytes again = m.bytes img ∧ m.sha256 again = m.sha256 img := by
  obtain ⟨decoded, names⟩ := accept_iff.mp ok
  rw [accept_iff]
  constructor
  · rintro ⟨_, now⟩
    exact ⟨now.1.symm.trans names.1, now.2.symm.trans names.2⟩
  · rintro ⟨bytes, sha⟩
    exact ⟨decoded, names.1.trans bytes.symm, names.2.trans sha.symm⟩

end CheckedIR.Reuse
