-- Copyright 2026 Anthropic PBC
-- SPDX-License-Identifier: Apache-2.0
-- Changed for Hirsel. Selected from X86Demo/Proofs/Instructions.lean, which imports Rattle's model
-- of Linux. `imul` also keeps the direction flag here.
import X86Demo.ProofInfra.Proofs.Insn

/-! The product of two registers. -/

namespace X86.User.WpEnv
open X86.Insn X86.Sem
variable {s : WpEnv} {a : IntRegs} {x : InstrState} {g src : Gpr} {y z : U64}

theorem Runs.undefineProduct {r : Regs} {u n operands Q}
    (k : ∀ f, f.df = r.flags.df → Q () { r with flags := f } x) :
    s.Runs (Sem.undefine u (n := n) operands [.pf, .af, .zf, .sf]) r x Q := by
  refine .bind ⟨trivial, fun free _ => ?_⟩
  cases free
  · refine .bind (.done rfl (.bind (.done rfl ?_)))
    generalize Flags.ofBits _ = own
    refine k _ ?_
    rfl
  · refine ⟨trivial, fun _ _ => ⟨trivial, fun _ _ => ⟨trivial, fun _ _ => ⟨trivial, fun _ _ =>
      k _ ?_⟩⟩⟩⟩
    rfl

theorem low_product (a b : U64) : Bits.slice (Sign.product .signed a b) 0 64 = a * b := by
  simp only [Bits.slice, Sign.product, Sign.extend, Bits.sext, Bits.zext, BitVec.ushiftRight_zero]
  rw [BitVec.setWidth_mul _ _ (by omega)]
  congr 1 <;> (ext i hi; simp [BitVec.getLsbD_signExtend, hi]; omega)

theorem Computes.imul {Q : IntRegs → Contents → Prop} (left : a.gpr.get g = y)
    (right : a.gpr.get src = z)
    (k : ∀ f, f.df = a.flags.df → Q { a.set g (y * z) with flags := f } x.mem) :
    s.Computes (.arithmetic (.imul .b64 (.inPlace g) (.reg (.low src)) .set)) a x Q := by
  subst left right
  rintro r _ rfl
  refine .bind (.done rfl ?_)
  refine .bind (.done rfl (.bind (.done rfl (.bind (.bind (.bind (.done rfl
    (.undefineProduct fun f same => ?_))))))))
  simp only [← low_product] at k
  refine ⟨rfl, _, rfl, k _ ?_⟩
  exact same

end X86.User.WpEnv
