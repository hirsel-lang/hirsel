import HirselMachine.Rules

/-! Running a bounded number of Rattle's instruction cycles, over its weakest preconditions. -/

namespace HirselMachine
open X86 X86.User X86.Insn X86.User.WpEnv

/-- What is fixed while the code runs: the processors' settings, the mapped pages, and which
bytes the thread owns. -/
structure Host where
  config : UserConfig
  space : AddressSpace
  footprint : Footprint

variable (M : Host)

/-- The cycle that starts with `r` and `m`. The only exception accepted is a page fault on a
page that is mapped, before the cycle has changed anything, so that it can be started again. -/
def Host.env (cpu : CpuModel) (r : Regs) (m : Contents) : WpEnv where
  config := M.config
  space := M.space
  footprint := M.footprint
  onFault e y := (∃ la acc cause, e = .pageFault la acc cause ∧
    (M.space.lookup acc.kind la.toNat).isSome) ∧ y = ⟨r, m, true⟩
  env := ⟨cpu, r⟩

/-- After exactly `n` of Rattle's instruction cycles (fetch, decode, execute), each on any
processor, `Q` holds. A page fault may ask for a cycle to be started again. -/
def Exec : Nat → (Regs → Contents → Prop) → Regs → Contents → Prop
  | 0, Q, r, m => Q r m
  | n + 1, Q, r, m => ∀ cpu, (M.env cpu r m).Wp (instructionCycle.run cpu r) ⟨r, m, false⟩
      fun r' y => y.saved = r ∧ Exec n Q r' y.mem

/-- `r` with these integer registers, once an instruction has been fetched. -/
def reg (r : Regs) (a : IntRegs) : Regs := withIntRegs { r with systemFlags.rf := false } a

variable {M} {r : Regs} {m : Contents} {Q : Regs → Contents → Prop} {n : Nat}

theorem reg_ordinary {h} (o : Ordinary h r) (a) : Ordinary h (reg r a) :=
  ⟨{ o.user with }, o.system, o.hidden⟩

theorem offset_toNat {base : U64} {k size : Nat} (low : base.toNat + size < 2 ^ 47) (le : k ≤ size) :
    (base + Bits.ofNat 64 k).toNat = base.toNat + k := toNat_add (by omega)

theorem Exec.mono {Q' : Regs → Contents → Prop} (a : Exec M n Q r m) (k : ∀ r m, Q r m → Q' r m) :
    Exec M n Q' r m := by
  induction n generalizing r m with
  | zero => exact k _ _ a
  | succ n ih => exact fun cpu => (a cpu).mono fun _ _ b => ⟨b.1, ih b.2⟩

/-- One instruction of code that starts at `base`. -/
theorem Exec.step {base : U64} {bytes : List Byte} {i : Instr} (k len : Nat)
    (decodes : ∀ cpu, Decodes cpu ((bytes.drop k).take len) i)
    (o : Ordinary M.config r) (held : PointsTo M.space M.footprint m .execute base.toNat bytes)
    (low : base.toNat + bytes.length < 2 ^ 47) (rip : r.rip = base + Bits.ofNat 64 k)
    (inside : k + len ≤ bytes.length)
    (computes : ∀ cpu, (M.env cpu r m).Restarts ⟨r, m, false⟩ → (M.env cpu r m).Computes i
      ⟨r.gpr, base + Bits.ofNat 64 (k + len), r.flags⟩ ⟨r, m, false⟩
      fun b m' => Exec M n Q (reg r b) m') :
    Exec M (n + 1) Q r m := by
  intro cpu
  have restarts : (M.env cpu r m).Restarts ⟨r, m, false⟩ :=
    fun la acc cause mapped => ⟨⟨la, acc, cause, rfl, mapped⟩, rfl⟩
  have address : r.rip.toNat = base.toNat + k := rip ▸ offset_toNat low (by omega)
  have size : ((bytes.drop k).take len).length = len :=
    List.length_take_of_le (List.length_drop ▸ by omega)
  refine Wp.cycle (s := M.env cpu r m) (bytes := (bytes.drop k).take len) rfl rfl o rfl
    (by omega) (address ▸ held.slice k len) (decodes cpu) restarts ?_
  refine (computes cpu restarts _ (o.fetched _) ?_).mono ?_
  · rw [size]
    simp only [intRegs, fetched, IntRegs.mk.injEq, true_and, and_true]
    rw [rip, BitVec.add_assoc, Bits.ofNat, Bits.ofNat, ← BitVec.ofNat_add]
  · rintro _ _ y ⟨saved, b, rfl, there⟩
    exact ⟨o.user.noStep, saved, there⟩

/-- `Exec.step` from registers that an earlier step left. -/
theorem Exec.next {base : U64} {bytes : List Byte} {i : Instr} {t : Table Gpr U64} {f : Flags}
    (k len : Nat) (decodes : ∀ cpu, Decodes cpu ((bytes.drop k).take len) i)
    (o : Ordinary M.config r) (held : PointsTo M.space M.footprint m .execute base.toNat bytes)
    (low : base.toNat + bytes.length < 2 ^ 47) (inside : k + len ≤ bytes.length)
    (computes : ∀ (s : WpEnv) (saved : Regs), s.space = M.space → s.footprint = M.footprint →
      Plain saved.user → s.Restarts ⟨saved, m, false⟩ →
      s.Computes i ⟨t, base + Bits.ofNat 64 (k + len), f⟩ ⟨saved, m, false⟩
      fun b m' => Exec M n Q (reg r b) m') :
    Exec M (n + 1) Q (reg r ⟨t, base + Bits.ofNat 64 k, f⟩) m :=
  .step k len decodes (reg_ordinary o _) held low rfl inside fun cpu restarts =>
    computes (M.env cpu _ m) _ rfl rfl (reg_ordinary o _).user restarts

end HirselMachine
