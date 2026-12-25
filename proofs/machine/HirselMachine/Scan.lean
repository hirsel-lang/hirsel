import HirselMachine.Shared

namespace HirselMachine
open X86 X86.User X86.Insn X86.User.WpEnv

def scanCode : List Byte :=
  [72, 139, 79, 8, 72, 139, 63, 49, 192, 72, 57, 200, 116, 12, 64, 56, 52, 7,
    116, 6, 72, 141, 64, 1, 117, 239, 49, 210, 195].map (BitVec.ofNat 8)

def scanSteps (byte : Byte) : List Byte → Nat
  | [] => 4
  | x :: xs => if x = byte then 6 else scanSteps byte xs + 6

variable {M : Host} {base sp back : U64} {header : UInt64} {data : U64} {r : Regs} {m : Contents}
  {xs : List Byte} {byte : Byte}

private abbrev Start (M : Host) (base sp back : U64) (header : UInt64) (byte : Byte)
    (r : Regs) (m : Contents) := Entry M scanCode base sp back (byteArgs header byte) r m

private def Kept (t : Table Gpr U64) (r : Regs) : Prop :=
  ∀ g, g ∉ Gpr.rax :: .rdx :: scratchRegs → t.get g = r.gpr.get g

private theorem finish {ptr : U64} {len : Nat} (e : Start M base sp back header byte r m) (t : Table Gpr U64)
    (f : Flags) (n : Nat) (rax : t.get .rax = Bits.ofNat 64 n) (kept : Kept t r)
    (df : f.df = r.flags.df) :
    Bounded M base scanCode ⟨header.toBitVec, ptr, len, sp⟩ 2 (Returned sp back (Bits.ofNat 64 n) scratchRegs r m)
      (reg r ⟨t, base + Bits.ofNat 64 26, f⟩) m := by
  refine .next 26 2 (by decode_rfl) e.ordinary e.code e.codeLow (by decide) (by trivial)
    fun _ _ _ _ _ _ => .clear (g := .rdx) fun f' d => ?_
  refine .next 28 1 (by decode_rfl) e.ordinary e.code e.codeLow (by decide) (by exact (get_other (by decide)).trans ((kept .rsp (by decide)).trans e.rsp))
    fun _ _ pages own plain restart => .ret (sp := sp) (v := back) plain restart e.aligned
      e.stackLow ((get_other (by decide)).trans ((kept .rsp (by decide)).trans e.rsp)) e.backLow
      (by rw [pages, own]; exact e.returnAddress) ?_
  refine ⟨rfl, get_same, (get_other (by decide)).trans ((get_other (by decide)).trans rax),
    (get_other (by decide)).trans get_same, fun g out => ?_, d.trans df, rfl, _, rfl⟩
  simp only [List.mem_cons, not_or] at out
  exact (get_other out.2.2.1).trans ((get_other out.2.1).trans
    (kept g (by simp only [List.mem_cons, not_or]; exact ⟨out.1, out.2.1, out.2.2.2⟩)))

private theorem targetLow (e : Start M base sp back header byte r m) (k : Nat) (ok : k ≤ 29) :
    (base + Bits.ofNat 64 k).toNat < 2 ^ 47 := by
  have low : base.toNat + 29 < 2 ^ 47 := e.codeLow
  rw [offset_toNat low ok]
  omega

private theorem checkLength {a : Region} (e : Start M base sp back header byte r m) {n : Nat}
    (t : Table Gpr U64) (f : Flags) (i len : Nat) (le : i ≤ len) (small : len ≤ 2 ^ 47)
    (rax : t.get .rax = Bits.ofNat 64 i) (rcx : t.get .rcx = Bits.ofNat 64 len)
    (Q : Regs → Contents → Prop)
    (done : i = len → ∀ f' : Flags, f'.df = f.df →
      Bounded M base scanCode a n Q (reg r ⟨t, base + Bits.ofNat 64 26, f'⟩) m)
    (more : i < len → ∀ f' : Flags, f'.df = f.df →
      Bounded M base scanCode a n Q (reg r ⟨t, base + Bits.ofNat 64 14, f'⟩) m) :
    Bounded M base scanCode a (n + 2) Q (reg r ⟨t, base + Bits.ofNat 64 9, f⟩) m := by
  refine .next 9 3 (by decode_rfl) e.ordinary e.code e.codeLow (by decide) (by trivial)
    fun _ _ _ _ _ _ => .cmp (g := .rax) (src := .rcx) rax rcx fun f' d _ zero => ?_
  have eq : f'.zf = true ↔ i = len := by
    rw [zero, beq_iff_eq, BitVec.sub_eq_iff_eq_add, BitVec.zero_add, ← BitVec.toNat_inj]
    simp only [Bits.ofNat, BitVec.toNat_ofNat]
    omega
  have toEnd : base + Bits.ofNat 64 (12+2) + 12#64 = base + Bits.ofNat 64 26 := by
    rw [BitVec.add_assoc]; rfl
  refine .next 12 2 (by decode_rfl) e.ordinary e.code e.codeLow (by decide) (by trivial)
    fun _ _ _ _ _ _ => .jcc (cond := .equal) (offset := 12#64)
      (toEnd.symm ▸ targetLow e 26 (by decide)) (fun yes => ?_) (fun no => ?_)
  · simp only [toEnd]
    exact done (eq.mp yes) f' d
  · have ne : i ≠ len := fun h => Bool.noConfusion (no.symm.trans (eq.mpr h))
    exact more (by omega) f' d

private theorem loop (e : Start M base sp back header byte r m)
    (b : Borrowed M m header.toBitVec data xs) (small : xs.length ≤ 2 ^ 47)
    (rest : List Byte) (i : Nat) (at_i : xs.drop i = rest) (le : i ≤ xs.length)
    (t : Table Gpr U64) (f : Flags) (kept : Kept t r) (df : f.df = r.flags.df)
    (rax : t.get .rax = Bits.ofNat 64 i) (rcx : t.get .rcx = Bits.ofNat 64 xs.length)
    (rdi : t.get .rdi = data) (rsi : Bits.zext 8 (t.get .rsi) = byte) :
    Bounded M base scanCode ⟨header.toBitVec, data, xs.length, sp⟩ (scanSteps byte rest)
      (Returned sp back (Bits.ofNat 64 (i + rest.idxOf byte)) scratchRegs r m)
      (reg r ⟨t, base + Bits.ofNat 64 9, f⟩) m := by
  induction rest generalizing i t f with
  | nil =>
    have endAt := congrArg List.length at_i
    simp only [List.length_drop, List.length_nil] at endAt
    exact checkLength (n := 2) e t f i xs.length le small rax rcx _
      (fun _ f' d => finish e t f' i rax kept (d.trans df)) (fun lt => by omega)
  | cons x tail ih =>
    have item := List.getElem?_drop (xs := xs) (i := i) (j := 0)
    rw [at_i, Nat.add_zero] at item
    have found : xs[i]? = some x := item.symm
    have lt := (List.getElem?_eq_some_iff.1 found).1
    have endOfData := b.extent (by intro h; rw [h] at found; simp at found)
    have addr : (data + Bits.ofNat 64 i).toNat = data.toNat + i := toNat_add (by omega)
    have one : PointsTo M.space M.footprint m .read (data.toNat + i) [x] := by
      have part := b.bytes.slice i 1
      rw [at_i] at part
      exact part
    have cost : scanSteps byte (x :: tail) = (if x = byte then 2 else scanSteps byte tail + 2) + 4 := by
      rw [scanSteps]; split <;> rfl
    rw [cost]
    refine checkLength e t f i xs.length le small rax rcx _ (fun h => by omega) ?_
    intro _ f1 d1
    refine .next 14 4 (by decode_rfl) e.ordinary e.code e.codeLow (by decide) (by exact ⟨i, lt, by rw [rdi, rax]⟩)
      fun _ _ pages own plain restart => .compareByte (v := x) (addr := data + Bits.ofNat 64 i)
        plain restart (by change t.get .rdi + t.get .rax = _; rw [rdi, rax]) rsi (by rw [addr]; omega)
        (by rw [pages, own, addr]; exact one) fun f2 d2 zero => ?_
    have eq : f2.zf = true ↔ x = byte := by
      rw [zero, beq_iff_eq, BitVec.sub_eq_iff_eq_add, BitVec.zero_add]
    have toEnd : base + Bits.ofNat 64 (18+2) + 6#64 = base + Bits.ofNat 64 26 := by
      rw [BitVec.add_assoc]; rfl
    refine .next 18 2 (by decode_rfl) e.ordinary e.code e.codeLow (by decide) (by trivial)
      fun _ _ _ _ _ _ => .jcc (cond := .equal) (offset := 6#64)
        (toEnd.symm ▸ targetLow e 26 (by decide)) (fun yes => ?_) (fun no => ?_)
    · have hit := eq.mp yes
      simp only [toEnd, List.idxOf_cons, beq_iff_eq, hit, ite_true]
      exact finish e t f2 i rax kept (d2.trans (d1.trans df))
    · have miss : x ≠ byte := fun h => Bool.noConfusion (no.symm.trans (eq.mpr h))
      rw [ite_eq_right miss, List.idxOf_cons, ite_eq_right (by simpa using miss),
        show i + (tail.idxOf byte + 1) = i + 1 + tail.idxOf byte by omega]
      refine .next 20 4 (by decode_rfl) e.ordinary e.code e.codeLow (by decide) (by trivial)
        fun _ _ _ _ _ _ => .leaDisp (seg := .ds) (base := .rax) (g := .rax) (disp := 1#64) rax ?_
      have again : base + Bits.ofNat 64 (24+2) + (-17#64) = base + Bits.ofNat 64 9 := by
        rw [BitVec.add_assoc]; rfl
      refine .next 24 2 (by decode_rfl) e.ordinary e.code e.codeLow (by decide) (by trivial)
        fun _ _ _ _ _ _ => .jcc (cond := .notEqual) (offset := -17#64)
          (again.symm ▸ targetLow e 9 (by decide)) (fun _ => ?_) (fun stop => ?_)
      · simp only [again]
        refine ih (i+1) (by rw [← List.drop_drop, at_i]; rfl) lt _ f2
          (fun g out => ?_) (d2.trans (d1.trans df)) ?_
          ((get_other (by decide)).trans rcx) ((get_other (by decide)).trans rdi) ?_
        · exact (get_other (fun h => out (List.mem_cons.mpr (.inl h)))).trans (kept g out)
        · exact get_same.trans (BitVec.ofNat_add i 1).symm
        · exact (congrArg (Bits.zext 8) (get_other (by decide))).trans rsi
      · change (!f2.zf) = false at stop
        exact False.elim (miss (eq.mp (by simpa using stop)))

theorem scan_runs (e : Start M base sp back header byte r m)
    (b : Borrowed M m header.toBitVec data xs) (small : xs.length ≤ 2 ^ 47) :
    Bounded M base scanCode ⟨header.toBitVec, data, xs.length, sp⟩ (scanSteps byte xs + 3)
      (Returned sp back (Bits.ofNat 64 (xs.idxOf byte)) scratchRegs r m) r m := by
  obtain ⟨_, ⟨⟩, rdi⟩ := e.arguments 0 header rfl
  obtain ⟨_, ⟨⟩, rsi⟩ := e.arguments 1 (UInt64.ofNat byte.toNat) rfl
  have start : r.rip = base + Bits.ofNat 64 0 := e.rip.trans (BitVec.add_zero base).symm
  have low := b.low
  have aligned := b.aligned
  have lenAddr : Bits.toNat (header.toBitVec + 8#64) = Bits.toNat header.toBitVec + 8 := toNat_add (by omega)
  refine .step 0 4 (by decode_rfl) e.ordinary e.code e.codeLow start (by decide) (by exact Or.inr (congrArg (· + 8#64) rdi))
    fun _ restart => .header (dst := .rcx) (base := .rdi) (disp := 8#64)
      (v := Bits.ofNat 64 xs.length) e.ordinary.user restart (congrArg (· + 8#64) rdi)
      (by rw [lenAddr]; omega) (by rw [lenAddr]; omega) (by rw [lenAddr]; exact b.len) ?_
  refine .next 4 3 (by decode_rfl) e.ordinary e.code e.codeLow (by decide) (by exact Or.inl ((BitVec.add_zero _).trans ((get_other (by decide)).trans rdi)))
    fun _ _ pages own plain restart => .header (dst := .rdi) (base := .rdi) (disp := 0#64)
      (v := data) (addr := header.toBitVec) plain restart
      ((BitVec.add_zero _).trans ((get_other (by decide)).trans rdi)) aligned
      (by omega) (by rw [pages, own]; exact b.ptr) ?_
  refine .next 7 2 (by decode_rfl) e.ordinary e.code e.codeLow (by decide) (by trivial)
    fun _ _ _ _ _ _ => .clear (g := .rax) fun f d => ?_
  rw [← Nat.zero_add (xs.idxOf byte)]
  refine loop e b small xs 0 rfl (Nat.zero_le _) _ f ?_ d get_same
    ((get_other (by decide)).trans ((get_other (by decide)).trans get_same))
    ((get_other (by decide)).trans get_same) ?_
  · intro g out
    simp only [scratchRegs, List.mem_cons, not_or] at out
    exact (get_other out.1).trans ((get_other out.2.2.2.2.1).trans (get_other out.2.2.1))
  · have eq := (get_other (t := r.gpr) (g := .rcx) (v := Bits.ofNat 64 xs.length)
        (i := .rsi) (by decide)).trans rsi
    refine (congrArg (Bits.zext 8) ((get_other (by decide)).trans
      ((get_other (by decide)).trans eq))).trans ?_
    apply BitVec.eq_of_toNat_eq
    simp [Bits.zext, Bits.toNat]
    omega

end HirselMachine
