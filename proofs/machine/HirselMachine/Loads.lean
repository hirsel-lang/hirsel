import HirselMachine.Rules

namespace X86.User.WpEnv
open X86.Insn
variable {s : WpEnv} {a : IntRegs} {x : InstrState} {r : Regs}
  {Q : IntRegs → Contents → Prop}

theorem Runs.loadByte {la : U64} {v : Byte} {P} (o : Ordinary s.config r)
    (plain : Plain x.saved.user) (restarts : s.Restarts x)
    (low : la.toNat < 2 ^ 47) (held : PointsTo s.space s.footprint x.mem .read la.toNat [v])
    (k : P v r x) :
    s.Runs (Sem.locate .ds la 1 .read) r x fun loc r y => s.Runs (Sem.load 8 loc) r y P := by
  have span : Span la 1 := ⟨by omega, by omega⟩
  have ⟨p, found, value, allowed⟩ := held.byte 0 v rfl
  rw [Nat.add_zero] at found
  refine .bind (.done (o.linearAligned (.flat rfl span) span) ?_)
  refine .bind (.done (o.programAccess _) ?_)
  rw [Physical.locate, show min 1 (pageBytes - la.toNat % pageBytes) = 1 by unfold pageBytes; omega,
    ite_eq_left (by rfl), Physical.locateLines, ite_eq_left (leb_iff.2 (by unfold lineBytes; omega))]
  refine .lift (.bind (.translate plain low found restarts ?_))
  change s.Runs (Sem.load 8 [p]) r x P
  refine .bind (.done rfl (.lift ?_))
  have whole (cpu) : Physical.tears cpu .ordinary p 1 = .ret false := by
    have fits : Physical.within 8 p 1 = true := leb_iff.2 (by omega)
    simp [Physical.tears, Physical.tearing, fits]
    rfl
  change s.Wp (Physical.load _ .ordinary 8 [p]) _ _
  simp only [Physical.load, Physical.split, List.headD, List.length_cons, List.length_nil, whole]
  refine ⟨trivial, .inl ⟨?_, fun seen same => ?_⟩⟩
  · intro j inside
    obtain rfl := List.mem_singleton.1 inside
    exact ⟨_, found⟩
  · have eq : v = 0#8 ||| Bits.zext 8 (seen.read 8 [p]) <<< 0 := by
      simp [Contents.read, Bits.ofBytes, Bits.ofList, Bits.zext, Bits.ofNat, Bits.toNat,
        same p allowed, value]
    rwa [eq] at k

theorem Computes.header {dst base : Gpr} {disp addr v : U64}
    (plain : Plain x.saved.user) (restarts : s.Restarts x)
    (atAddr : a.gpr.get base + disp = addr) (aligned : addr.toNat % 8 = 0)
    (low : addr.toNat < 2 ^ 47) (held : PointsTo s.space s.footprint x.mem .read addr.toNat v.toBytes)
    (k : Q (a.set dst v) x.mem) :
    s.Computes (.move (.mov .b64 (.reg (.low dst)
      (.mem ⟨.ds, .regs (some base) none, disp, .b64⟩)))) a x Q := by
  rintro r o rfl
  have ea : effectiveAddress ⟨.ds, .regs (some base) none, disp, .b64⟩ s.env r = .ret (addr, r) := by
    rw [← atAddr]
    simp [effectiveAddress, AddrOrigin.value, pure, Bits.zext, intRegs]
    rfl
  refine .bind (.done rfl (.bind (.bind (.bind (.done ea ?_)))))
  refine .loadSlot plain restarts aligned low rfl o held ?_
  exact ⟨rfl, _, rfl, k⟩

theorem Computes.compareByte {addr : U64} {v byte : Byte}
    (plain : Plain x.saved.user) (restarts : s.Restarts x)
    (atAddr : a.gpr.get .rdi + a.gpr.get .rax = addr) (needle : Bits.zext 8 (a.gpr.get .rsi) = byte)
    (low : addr.toNat < 2 ^ 47) (held : PointsTo s.space s.footprint x.mem .read addr.toNat [v])
    (k : ∀ f, f.df = a.flags.df → f.zf = (v - byte == 0#8) → Q { a with flags := f } x.mem) :
    s.Computes (.arithmetic (.cmp .b8 (.mem
      ⟨.ds, .regs (some .rdi) (some ⟨.rax, .x1⟩), 0#64, .b64⟩ (.reg (.low .rsi))))) a x Q := by
  rintro r o rfl
  have ea : effectiveAddress ⟨.ds, .regs (some .rdi) (some ⟨.rax, .x1⟩), 0#64, .b64⟩ s.env r =
      .ret (addr, r) := by
    rw [← atAddr]
    simp [effectiveAddress, AddrOrigin.value, pure, Bits.zext, intRegs, Scale.shift]
    rfl
  refine .bind (.done rfl (.bind (.bind (.bind (.done ea ?_)))))
  refine .loadByte o plain restarts low held ?_
  subst needle
  refine ⟨rfl, _, rfl, k _ ?_ ?_⟩ <;> rfl

end X86.User.WpEnv
