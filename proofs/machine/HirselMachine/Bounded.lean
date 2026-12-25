import HirselMachine.Access

namespace HirselMachine
open X86 X86.User X86.Insn

variable {M : Host} {base : U64} {code : List Byte} {a : Region} {n : Nat}
  {Q : Regs → Contents → Prop} {r : Regs} {m : Contents} {i : Instr}

theorem Bounded.exec (h : Bounded M base code a n Q r m) : Exec M n Q r m := by
  induction n generalizing r m with
  | zero => exact h
  | succ n ih =>
    obtain ⟨_, cycle⟩ := h
    exact fun cpu => (cycle cpu).mono fun _ _ next => ⟨next.1, ih next.2⟩

theorem Bounded.step (k len : Nat)
    (decodes : ∀ cpu, Decodes cpu ((code.drop k).take len) i)
    (o : Ordinary M.config r) (held : PointsTo M.space M.footprint m .execute base.toNat code)
    (low : base.toNat + code.length < 2 ^ 47) (rip : r.rip = base + Bits.ofNat 64 k)
    (inside : k + len ≤ code.length) (allowed : a.allows r.gpr i)
    (computes : ∀ cpu, (M.env cpu r m).Restarts ⟨r, m, false⟩ → (M.env cpu r m).Computes i
      ⟨r.gpr, base + Bits.ofNat 64 (k + len), r.flags⟩ ⟨r, m, false⟩
      fun b m' => Bounded M base code a n Q (reg r b) m') :
    Bounded M base code a (n + 1) Q r m :=
  ⟨⟨k, len, i, inside, rip, decodes, allowed⟩,
    Exec.step k len decodes o held low rip inside computes⟩

theorem Bounded.next {t : Table Gpr U64} {f : Flags}
    (k len : Nat) (decodes : ∀ cpu, Decodes cpu ((code.drop k).take len) i)
    (o : Ordinary M.config r) (held : PointsTo M.space M.footprint m .execute base.toNat code)
    (low : base.toNat + code.length < 2 ^ 47) (inside : k + len ≤ code.length)
    (allowed : a.allows t i)
    (computes : ∀ (s : WpEnv) (saved : Regs), s.space = M.space → s.footprint = M.footprint →
      Plain saved.user → s.Restarts ⟨saved, m, false⟩ →
      s.Computes i ⟨t, base + Bits.ofNat 64 (k + len), f⟩ ⟨saved, m, false⟩
      fun b m' => Bounded M base code a n Q (reg r b) m') :
    Bounded M base code a (n + 1) Q (reg r ⟨t, base + Bits.ofNat 64 k, f⟩) m :=
  ⟨⟨k, len, i, inside, rfl, decodes, allowed⟩,
    Exec.next k len decodes o held low inside computes⟩

end HirselMachine
