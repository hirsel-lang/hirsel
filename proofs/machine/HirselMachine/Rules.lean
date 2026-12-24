import HirselMachine.Rattle.Stack

/-! Rules for register instructions, proved from Rattle's `Instr.dispatch`. They keep the direction
flag, which Rattle's own rules leave open. -/

namespace X86.User.WpEnv
open X86.Insn X86.Sem
variable {s : WpEnv} {a : IntRegs} {x : InstrState} {g src : Gpr} {Q : IntRegs → Contents → Prop}
  {y z : U64}

theorem Computes.leaDisp {seg base disp} (left : a.gpr.get base = y)
    (k : Q (a.set g (y + disp)) x.mem) :
    s.Computes (.move (.lea .b64 g ⟨seg, .regs (some base) none, disp, .b64⟩)) a x Q := by
  subst left
  rintro r _ rfl
  have e : AddrOrigin.value r (.regs (some base) none) + disp = r.gpr.get base + disp := by
    simp [AddrOrigin.value]
  change Q ((intRegs r.user).set g (r.gpr.get base + disp)) x.mem at k
  rw [← e] at k
  exact ⟨rfl, _, rfl, k⟩

theorem Computes.xor (left : a.gpr.get g = y) (right : a.gpr.get src = z)
    (k : ∀ f, f.df = a.flags.df → Q { a.set g (y ^^^ z) with flags := f } x.mem) :
    s.Computes (alu .xor .b64 g src) a x Q := by
  subst left right
  rintro r _ rfl
  refine ⟨trivial, fun free _ => ?_⟩
  cases free
  · refine ⟨rfl, _, rfl, k _ ?_⟩
    rfl
  · refine ⟨trivial, fun _ _ => ⟨rfl, _, rfl, k _ ?_⟩⟩
    rfl

/-- `mov r32, r32` clears the upper half, as every write of 32 bits does. -/
theorem Computes.low (right : a.gpr.get src = y)
    (k : Q (a.set g (Bits.zext 64 (Bits.zext 32 y))) x.mem) :
    s.Computes (.move (.mov .b32 (.reg (.low g) (.reg (.low src))))) a x Q := by
  subst right
  rintro r _ rfl
  exact ⟨rfl, _, rfl, k⟩

theorem Computes.mask {bits : BitVec 32} (left : a.gpr.get g = y)
    (k : ∀ f, f.df = a.flags.df →
      Q { a.set g (Bits.zext 64 (Bits.zext 32 y &&& bits)) with flags := f } x.mem) :
    s.Computes (.arithmetic (.alu .and .b32 (.inPlace (.reg (.low g) (.imm bits))) .set)) a x
      Q := by
  subst left
  rintro r _ rfl
  refine ⟨trivial, fun free _ => ?_⟩
  cases free
  · refine ⟨rfl, _, rfl, k _ ?_⟩
    rfl
  · refine ⟨trivial, fun _ _ => ⟨rfl, _, rfl, k _ ?_⟩⟩
    rfl

theorem Computes.add (left : a.gpr.get g = y) (right : a.gpr.get src = z)
    (k : ∀ f, f.df = a.flags.df →
      Q { a.set g (Bits.zext 64 (Bits.zext 32 y + Bits.zext 32 z)) with flags := f } x.mem) :
    s.Computes (alu .add .b32 g src) a x Q := by
  subst left right
  rintro r _ rfl
  refine ⟨rfl, _, rfl, k _ ?_⟩
  rfl

/-- `xor r32, r32` clears all 64 bits. -/
theorem Computes.clear (k : ∀ f, f.df = a.flags.df →
      Q { a.set g 0#64 with flags := f } x.mem) :
    s.Computes (alu .xor .b32 g g) a x Q := by
  rintro r _ rfl
  have e : Bits.zext 64 (AluOp.apply (Bits.zext 32 (r.gpr.get g)) (Bits.zext 32 (r.gpr.get g)) .xor)
      = 0#64 := by simp [Bits.zext, AluOp.apply]
  rw [← e] at k
  refine ⟨trivial, fun free _ => ?_⟩
  cases free
  · refine ⟨rfl, _, rfl, k _ ?_⟩
    rfl
  · refine ⟨trivial, fun _ _ => ⟨rfl, _, rfl, k _ ?_⟩⟩
    rfl

/-- The borrow out of a subtraction. -/
theorem borrow (a b : BitVec 64) :
    BitVec.getLsbD ((~~~a &&& b) ||| ((~~~a ||| b) &&& (a - b))) 63 = true ↔
      BitVec.toNat a < BitVec.toNat b := by
  have := a.isLt
  have := b.isLt
  have top (x : BitVec 64) : x.getLsbD 63 = decide (2 ^ 63 ≤ x.toNat) :=
    (BitVec.msb_eq_getLsbD_last x).symm.trans (BitVec.msb_eq_decide x)
  simp only [BitVec.getLsbD_or, BitVec.getLsbD_and, BitVec.getLsbD_not]
  rw [top a, top b, top (a - b), BitVec.toNat_sub]
  simp only [Bool.or_eq_true, Bool.and_eq_true, Bool.not_eq_true', decide_eq_true_eq,
    decide_eq_false_iff_not]
  omega

theorem carry_eq_ult (a b : U64) (f : Flags) : (compareFlags a b f).cf = Bits.ult a b :=
  Bool.eq_iff_iff.2 ((borrow a b).trans (iff_of_eq Nat.blt_eq).symm)

theorem Computes.cmp (left : a.gpr.get g = y) (right : a.gpr.get src = z)
    (k : ∀ f, f.df = a.flags.df → f.cf = Bits.ult y z → f.zf = (y - z == 0#64) →
      Q { a with flags := f } x.mem) :
    s.Computes (.arithmetic (.cmp .b64 (.reg (.low g) (.reg (.low src))))) a x Q := by
  subst left right
  rintro r _ rfl
  refine ⟨rfl, _, rfl, k _ ?_ ?_ ?_⟩
  · rfl
  · exact carry_eq_ult _ _ _
  · rfl

/-- `setcc r8` replaces the low byte only, so the register must be clear before. -/
theorem Computes.setcc {cond} (clear : a.gpr.get g = 0#64)
    (k : Q (a.set g (Bits.ofBool 64 (cond.holds a.flags))) x.mem) :
    s.Computes (.bitOps (.setcc cond (.reg (.low g)))) a x Q := by
  have e : (a.gpr.get g).splice 0 (Bits.ofBool 8 (cond.holds a.flags)) =
      Bits.ofBool 64 (cond.holds a.flags) := by
    rw [clear]
    cases cond.holds a.flags <;> decide
  rw [← e] at k
  rintro r _ rfl
  exact ⟨rfl, _, rfl, k⟩

end X86.User.WpEnv
