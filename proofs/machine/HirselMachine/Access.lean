import HirselMachine.Run

namespace HirselMachine
open X86 X86.User X86.Insn

structure Region where
  header : U64
  data : U64
  length : Nat
  sp : U64

/-- Only these decoded forms are admitted. Check the actual operand, even for a load whose
value is discarded. DS is flat in ordinary long mode. LEA does not access memory. -/
def Region.allows (a : Region) (t : Table Gpr U64) : Instr → Prop
  | .move (.mov .b64 (.reg _ (.mem ⟨.ds, .regs (some base) none, disp, .b64⟩))) =>
    t.get base + disp = a.header ∨ t.get base + disp = a.header + 8#64
  | .arithmetic (.cmp .b8 (.mem
      ⟨.ds, .regs (some base) (some ⟨index, .x1⟩), 0#64, .b64⟩ (.reg _))) =>
    ∃ i, i < a.length ∧ t.get base + t.get index = a.data + Bits.ofNat 64 i
  | .branch (.ret .b64 0#16) => t.get .rsp = a.sp
  | .move (.lea .b64 _ _) | .branch (.jcc _ .b64 _)
  | .arithmetic (.cmp .b64 (.reg _ (.reg _)))
  | .arithmetic (.alu .xor .b32 (.inPlace (.reg _ (.reg _))) .set) => True
  | _ => False

/-- Each cycle is an ordinary Rattle execution. Its instruction must also decode at this RIP
in the selected code, with all operands in range before execution. -/
def Bounded (M : Host) (base : U64) (code : List Byte) (a : Region) :
    Nat → (Regs → Contents → Prop) → Regs → Contents → Prop
  | 0, Q, r, m => Q r m
  | n+1, Q, r, m =>
    (∃ k len i, k + len ≤ code.length ∧ r.rip = base + Bits.ofNat 64 k ∧
      (∀ cpu, Decodes cpu ((code.drop k).take len) i) ∧ a.allows r.gpr i) ∧
    Exec M 1 (Bounded M base code a n Q) r m

end HirselMachine
