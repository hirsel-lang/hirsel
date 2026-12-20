import CheckedIR.AxiomAudit
import CheckedIR.StoreSequence
import CheckedIR.TypedClaim

/-!
The build's root theorem of `hirsel.claim.store.sequence_successor.v1`,
`CheckedIR.storeSequenceProof : StoreSequenceTyped EvidenceData.bundle`, restated through
`Decode.findDefinition`, `validateDefinition` and `evalValid` so weakening it fails the build.
-/

namespace CheckedIR

open Spec in
theorem storeSequenceProof : StoreSequenceTyped EvidenceData.bundle := by
  intro source origin counter target first retained initial schemas
  obtain ⟨vb, r, hvb, heval, hbool⟩ :=
    StoreSequence.spec source origin counter target first retained initial schemas
  unfold StoreSequence.decoded at hvb
  cases hf : Decode.findDefinition EvidenceData.bundle "transfer.sequence_successor" with
  | error e => rw [StoreSequence.selector, hf] at hvb; cases hvb
  | ok ev => rw [StoreSequence.selector, hf] at hvb; exact ⟨ev, vb, r, rfl, hvb, heval, hbool⟩

audit_axioms

end CheckedIR
