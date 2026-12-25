import CheckedIR.AxiomAudit
import CheckedIR.StoreCrashRecovery
import CheckedIR.CheckedArith32

/-!
Kernel-checked smoke guards and axiom audit covering `CheckedIR.StoreCrashRecovery` and
`CheckedIR.CheckedArith32`. The build fails if any theorem in either module is missing or depends
on an axiom outside Lean's three standard axioms (`propext`, `Classical.choice`, `Quot.sound`).
-/

namespace CheckedIR.CoreInvariantsAudit

open StoreCrashRecovery CheckedArith32

-- Store crash-recovery smoke checks: WAL prefix truncation, A/B selection, and recovery idempotence.
#guard goodPrefix [some 1, some 2, none, some 3] = [1, 2]
#guard selectManifest (some ⟨1, []⟩) (some ⟨2, [1]⟩) = some ⟨2, [1]⟩
#guard selectManifest (none : Option (Manifest Nat)) (some ⟨3, [1, 2]⟩) = some ⟨3, [1, 2]⟩
#guard recoverDisk (recoverDisk {
  slot0 := ⟨some ⟨2, [1]⟩, some ⟨2, [1]⟩⟩
  slot1 := ⟨some ⟨1, []⟩, some ⟨1, []⟩⟩
  walBase := []
  walFrames := [some 1, some 2, none, some 9]
  walDur := 2
}) = recoverDisk {
  slot0 := ⟨some ⟨2, [1]⟩, some ⟨2, [1]⟩⟩
  slot1 := ⟨some ⟨1, []⟩, some ⟨1, []⟩⟩
  walBase := []
  walFrames := [some 1, some 2, none, some 9]
  walDur := 2
}

-- 32-bit checked ALU & ZST layout smoke checks.
#guard alignUp 0 8 = 0
#guard alignUp 5 4 = 8
#guard stride ⟨0, 16⟩ = 0
#guard arraySize ⟨0, 16⟩ 1024 = 0
#guard stride ⟨5, 4⟩ = 8
#guard arraySize ⟨5, 4⟩ 3 = 24

open Lean Elab Command in
run_cmd do
  let env ← getEnv
  for name in [
      `CheckedIR.StoreCrashRecovery.goodPrefix_stops_at_corrupt,
      `CheckedIR.StoreCrashRecovery.wal_replay_checkpoint_equiv,
      `CheckedIR.StoreCrashRecovery.recoverDisk_idempotent,
      `CheckedIR.StoreCrashRecovery.recoverLog_recoverDisk,
      `CheckedIR.StoreCrashRecovery.crash_recovers_committed_prefix,
      `CheckedIR.StoreCrashRecovery.power_cut_at_any_step_safe,
      `CheckedIR.StoreCrashRecovery.post_mirror_single_slot_loss_safe,
      `CheckedIR.StoreCrashRecovery.ab_slots_necessary,
      `CheckedIR.StoreCrashRecovery.mirror_barrier_necessary,
      `CheckedIR.CheckedArith32.u32_add_checked_equiv,
      `CheckedIR.CheckedArith32.u32_sub_checked_equiv,
      `CheckedIR.CheckedArith32.u32_mul_widen64_equiv,
      `CheckedIR.CheckedArith32.u32_div_checked_equiv,
      `CheckedIR.CheckedArith32.u32_rem_checked_equiv,
      `CheckedIR.CheckedArith32.u32_div_rem_identity,
      `CheckedIR.CheckedArith32.u32_shl_checked_equiv,
      `CheckedIR.CheckedArith32.u32_shr_checked_equiv,
      `CheckedIR.CheckedArith32.u32_result_canonical,
      `CheckedIR.CheckedArith32.shl32_unmasked_64bit_diverges,
      `CheckedIR.CheckedArith32.alignUp_pow2_mask,
      `CheckedIR.CheckedArith32.zst_array_layout_sound,
      `CheckedIR.CheckedArith32.nonzero_array_elements_disjoint,
      `CheckedIR.CheckedArith32.unaligned_stride_breaks_alignment,
      `CheckedIR.CheckedArith32.zst_positive_stride_inflates_footprint
    ] do
    unless (env.find? name).any (·.isTheorem) do
      throwError "missing theorem {name}"

end CheckedIR.CoreInvariantsAudit

audit_axioms
