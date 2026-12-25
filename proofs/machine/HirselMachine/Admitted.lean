import CheckedIR.AxiomAudit
import CheckedIR.PowerOfTwoReference
import HirselMachine.Implements
import HirselMachine.PowerOfTwo
import HirselMachine.Subject

/-! The proof that lets a build use the replacement for each `member.is_power_of_two` that computes
as the one in `is_power_of_two.json` does. -/

namespace HirselMachine
open CheckedIR CheckedIR.PowerOfTwo

load_subject powerSubject "is_power_of_two.json" "member.is_power_of_two"

private theorem subject_value (x : UInt64) :
    evalBody powerSubject 64 [x] = .returned [reference x.toNat] := by
  have hx := x.toNat_lt
  change x.toNat < 2 ^ 64 at hx
  by_cases h0 : x.toNat = 0
  · have hz : x = 0 := UInt64.toNat_inj.mp (by simpa using h0)
    subst hz
    simp [powerSubject, evalBody, evalBlock, stepInsts, stepInst, evalUnsignedCompare, takeEdge,
      evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned, reference]
  · have hne : x ≠ 0 := fun h => h0 (by simp [h])
    have h1 : 1 ≤ x.toNat := by omega
    have hlt : x.toNat - 1 < 2 ^ 64 := by omega
    have hsub : (UInt64.ofNat (x.toNat - 1)).toNat = x.toNat - 1 := UInt64.toNat_ofNat_of_lt' hlt
    have hand : (x &&& UInt64.ofNat (x.toNat - 1) == 0) =
        decide (x.toNat &&& (x.toNat - 1) = 0) := by
      rw [Bool.eq_iff_iff, beq_iff_eq, decide_eq_true_iff, ← UInt64.toNat_inj, UInt64.toNat_and,
        hsub]
      rfl
    simp [powerSubject, evalBody, evalBlock, stepInsts, stepInst, evalUnsignedBinary,
      evalUnsignedCompare, takeEdge, evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned,
      reference, hne, h0, h1, hand]

theorem admitted : Implements powerSubject "member.is_power_of_two" (.words 1) "bool"
    [72, 141, 119, 255, 72, 49, 247, 49, 192, 49, 210, 72, 57, 254, 15, 146, 192, 195] := by
  refine implements_of 64 [.rsi, .rdi] (fun _ => 7) (by decide) (by decide) (by decide)
    fun args one => ?_
  obtain ⟨x, rfl⟩ := List.length_eq_one_iff.1 one
  refine ⟨_, subject_value x, fun M base sp back regs m e => ?_⟩
  rw [boolFor_unique (reference_bool x.toNat x.toNat_lt) (value_correct x)]
  exact replacement_runs e

end HirselMachine

audit_axioms
