import HirselMachine.Loads
import HirselMachine.Bounded
import HirselMachine.Implements
import CheckedIR.Eval
import HirselMachine.Admission
import HirselMachine.Rules

/-! What a proof about any code can use. The names in [`shared-roots`](../shared-roots) come first in
the export of every proof, so what they rest on is the same bytes in each one. -/

namespace HirselMachine
open X86 X86.User X86.Insn

/-- Run the decoder once per vendor. APX and all other processor settings stay arbitrary. -/
macro "decode_rfl" : tactic =>
  `(tactic| (rintro ⟨v, _, _, _, _, _⟩ apx; cases v <;> kernel_rfl))

theorem get_same {t : Table Gpr U64} {g : Gpr} {v : U64} : (t.set g v).get g = v := by
  simp [Table.get_set]

theorem get_other {t : Table Gpr U64} {g i : Gpr} {v : U64} (other : i ≠ g) :
    (t.set g v).get i = t.get i := by
  simp [Table.get_set, other]

end HirselMachine
