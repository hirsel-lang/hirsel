import CheckedIR.Eval
import HirselMachine.Admission
import HirselMachine.Rattle.Product
import HirselMachine.Rules
import X86.Proofs.Encode.RoundTrip

/-! What a proof about any code can use. The names in [`shared-roots`](../shared-roots) come first in
the export of every proof, so what they rest on is the same bytes in each one. -/

namespace HirselMachine
open X86 X86.User X86.Insn

/-- The bytes are one of the encodings that decode alike on every processor in 64-bit mode. -/
def portable (bs : List Byte) (i : Instr) : Bool :=
  (portableEncodings (Encode.baseline .long64 []) i).contains bs

theorem decodes_of {bs i} (m : portable bs i = true) (cpu) : Decodes cpu bs i :=
  fun _ => portableEncodingsDecode _ _ _ _ (Encode.extends_baseline rfl) (List.contains_iff_mem.1 m)

theorem get_same {t : Table Gpr U64} {g : Gpr} {v : U64} : (t.set g v).get g = v := by
  simp [Table.get_set]

theorem get_other {t : Table Gpr U64} {g i : Gpr} {v : U64} (other : i ≠ g) :
    (t.set g v).get i = t.get i := by
  simp [Table.get_set, other]

end HirselMachine
