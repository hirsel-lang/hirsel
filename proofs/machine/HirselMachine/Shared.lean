import CheckedIR.Eval
import HirselMachine.Admission
import HirselMachine.Rattle.Product
import HirselMachine.Rules

/-! What a proof about any code can use. The names in [`shared-roots`](../shared-roots) come first in
the export of every proof, so what they rest on is the same bytes in each one. -/

namespace HirselMachine
open X86 X86.User X86.Insn

/-- Proves `∀ cpu, Decodes cpu bytes i` by running the decoder on these bytes. It asks a processor
for its vendor and for APX, and the rest of the processor stays any. An instruction that depends on
another feature needs a case for that one too. -/
macro "decode_rfl" : tactic =>
  `(tactic| (rintro ⟨v, _, _, _, _, _⟩ apx; cases v <;> cases apx <;> kernel_rfl))

/-- The decoder extends a displacement byte. The recheck runs out of fuel on the literal. -/
theorem minus_one : (-1#64 : U64) = BitVec.signExtend 64 0xFF#8 := by decide

theorem get_same {t : Table Gpr U64} {g : Gpr} {v : U64} : (t.set g v).get g = v := by
  simp [Table.get_set]

theorem get_other {t : Table Gpr U64} {g i : Gpr} {v : U64} (other : i ≠ g) :
    (t.set g v).get i = t.get i := by
  simp [Table.get_set, other]

end HirselMachine
