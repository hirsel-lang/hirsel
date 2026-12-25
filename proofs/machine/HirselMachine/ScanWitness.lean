import HirselMachine.Outcome
import HirselMachine.Scan
import HirselMachine.Witness

namespace HirselMachine.ScanWitness
open X86 X86.User X86.Insn

private def identityPages : AddressSpace := .ofFn fun page =>
  some ⟨page, true, false, true, none⟩

private def access (p n : Nat) : Footprint where
  stable a := (0x500000 ≤ a ∧ a < 0x500010) ∨ (0x800800 ≤ a ∧ a < 0x800808) ∨
    (p ≤ a ∧ a < p + n)
  code a := 0x400000 ≤ a ∧ a < 0x400000 + 29
  writable _ := False

private def mem (p : U64) (xs : List Byte) : Contents := .ofFn fun a =>
  if a < 0x500000 then scanCode.getD (a - 0x400000) 0#8
  else if a < 0x500008 then p.toBytes.getD (a - 0x500000) 0#8
  else if a < 0x800800 then (Bits.ofNat 64 xs.length).toBytes.getD (a - 0x500008) 0#8
  else if a < 0x800808 then (Bits.toBytes 0x400100#64).getD (a - 0x800800) 0#8
  else xs.getD (a - p.toNat) 0#8

private def start (h : UserConfig) (byte : Byte) : Regs :=
  let r := regs h 0x500000#64
  { r with gpr := r.gpr.set .rsi (UInt64.ofNat byte.toNat).toBitVec }

private theorem mapped (a : Nat) :
    identityPages.lookup .read a = some a ∧ identityPages.lookup .execute a = some a := by
  have eq : a / pageBytes * pageBytes + a % pageBytes = a := by unfold pageBytes; omega
  exact ⟨congrArg some eq, congrArg some eq⟩

/-- Every list that fits above the example's stack, at any alignment. The only stable bytes
are the return address, two header words and the list. No other byte is available to read. -/
theorem witness (h : UserConfig) (p : U64) (xs : List Byte) (byte : Byte)
    (afterStack : 0x800808 ≤ p.toNat) (fits : p.toNat + xs.length ≤ 2 ^ 47) :
    let M : Host := ⟨h, identityPages, access p.toNat xs.length⟩
    Entry M scanCode 0x400000#64 0x800800#64 0x400100#64 (byteArgs 0x500000 byte)
      (start h byte) (mem p xs) ∧
    Borrowed M (mem p xs) 0x500000#64 p xs := by
  constructor
  · refine ⟨⟨⟨rfl, rfl, rfl, rfl, (by decide : nullDataSegments (user 0#64) = true),
        (by decide : (0#64).toNat < 2 ^ 47 - pageBytes)⟩, h.userMode 0, rfl⟩,
      ?_, by decide, rfl, ?_, rfl, by decide, ?_, by decide, ?_⟩
    · refine ⟨fun k x at_k => ?_⟩
      have lt : k < 29 := (List.getElem?_eq_some_iff.1 at_k).1
      refine ⟨0x400000+k, (mapped _).2, ?_, ⟨Nat.le_add_right _ _, Nat.add_lt_add_left lt _⟩⟩
      simp only [mem, Table.get_ofFn, ite_eq_left (show 0x400000+k < 0x500000 by omega),
        Nat.add_sub_cancel_left, List.getD_eq_getElem?_getD, at_k]
      rfl
    · simp [start, regs, user, Table.get_set]
    · refine ⟨fun k x at_k => ?_⟩
      have lt : k < 8 := (List.getElem?_eq_some_iff.1 at_k).1
      refine ⟨0x800800+k, (mapped _).1, ?_, Or.inr (Or.inl ⟨Nat.le_add_right _ _, (show 0x800800+k < 0x800808 by omega)⟩)⟩
      simp only [mem, Table.get_ofFn, ite_eq_right (show ¬0x800800+k < 0x500000 by omega),
        ite_eq_right (show ¬0x800800+k < 0x500008 by omega),
        ite_eq_right (show ¬0x800800+k < 0x800800 by omega),
        ite_eq_left (show 0x800800+k < 0x800808 by omega), Nat.add_sub_cancel_left,
        List.getD_eq_getElem?_getD, at_k]
      rfl
    · intro i y at_i
      match i with
      | 0 => cases at_i; exact ⟨.rdi, rfl, by simp [start, regs, user, Table.get_set]⟩
      | 1 => cases at_i; exact ⟨.rsi, rfl, get_same⟩
      | _+2 => cases at_i
  · refine ⟨rfl, by decide, ?_, ?_, fun _ => fits, ?_⟩
    · refine ⟨fun k x at_k => ?_⟩
      have lt : k < 8 := (List.getElem?_eq_some_iff.1 at_k).1
      refine ⟨0x500000+k, (mapped _).1, ?_, Or.inl ⟨Nat.le_add_right _ _, (show 0x500000+k < 0x500010 by omega)⟩⟩
      simp only [mem, Table.get_ofFn, ite_eq_right (show ¬0x500000+k < 0x500000 by omega),
        ite_eq_left (show 0x500000+k < 0x500008 by omega), Nat.add_sub_cancel_left,
        List.getD_eq_getElem?_getD, at_k]
      rfl
    · refine ⟨fun k x at_k => ?_⟩
      have lt : k < 8 := (List.getElem?_eq_some_iff.1 at_k).1
      refine ⟨0x500008+k, (mapped _).1, ?_, Or.inl ⟨(show 0x500000 ≤ 0x500008+k by omega), (show 0x500008+k < 0x500010 by omega)⟩⟩
      simp only [mem, Table.get_ofFn, ite_eq_right (show ¬0x500008+k < 0x500000 by omega),
        ite_eq_right (show ¬0x500008+k < 0x500008 by omega),
        ite_eq_left (show 0x500008+k < 0x800800 by omega), Nat.add_sub_cancel_left,
        List.getD_eq_getElem?_getD, at_k]
      rfl
    · refine ⟨fun k x at_k => ?_⟩
      have lt := (List.getElem?_eq_some_iff.1 at_k).1
      refine ⟨_, (mapped _).1, ?_, Or.inr (Or.inr ⟨Nat.le_add_right _ _, Nat.add_lt_add_left lt _⟩)⟩
      simp only [mem, Table.get_ofFn, ite_eq_right (show ¬p.toNat+k < 0x500000 by omega),
        ite_eq_right (show ¬p.toNat+k < 0x500008 by omega),
        ite_eq_right (show ¬p.toNat+k < 0x800800 by omega),
        ite_eq_right (show ¬p.toNat+k < 0x800808 by omega), Nat.add_sub_cancel_left,
        List.getD_eq_getElem?_getD, at_k]
      rfl

theorem reaches (h : UserConfig) (cpu : CpuModel) (p : U64) (xs : List Byte) (byte : Byte)
    (afterStack : 0x800808 ≤ p.toNat) (fits : p.toNat + xs.length ≤ 2 ^ 47) :
    ∃ r' m', Returned 0x800800#64 0x400100#64 (Bits.ofNat 64 (xs.idxOf byte)) scratchRegs
      (start h byte) (mem p xs) r' m' := by
  obtain ⟨entry, held⟩ := witness h p xs byte afterStack fits
  exact Exec.outcome cpu (scan_runs entry held (by omega)).exec

/-- On two hits the claimed result cannot be the second one. -/
theorem last_refused {h : UserConfig} {byte : Byte} {r' : Regs} {m' : Contents}
    (done : Returned 0x800800#64 0x400100#64 (Bits.ofNat 64 ([byte, byte].idxOf byte)) scratchRegs
      (start h byte) (mem 0x900000#64 [byte, byte]) r' m') : r'.gpr.get .rax ≠ 1#64 := by
  rw [done.result, List.idxOf_cons_self]
  decide

/-- Even comparing and discarding the byte at the end of the span violates the access rule. -/
theorem overread_refused (a : Region) (t : Table Gpr U64) (small : a.length ≤ 2^47)
    (ptr : t.get .rdi = a.data) (past : t.get .rax = Bits.ofNat 64 a.length) :
    ¬ a.allows t (.arithmetic (.cmp .b8 (.mem
      ⟨.ds, .regs (some .rdi) (some ⟨.rax, .x1⟩), 0#64, .b64⟩ (.reg (.low .rsi))))) := by
  rintro ⟨i, lt, eq⟩
  rw [ptr, past, ← BitVec.toNat_inj, BitVec.toNat_add, BitVec.toNat_add] at eq
  simp only [Bits.ofNat, BitVec.toNat_ofNat] at eq
  omega

end HirselMachine.ScanWitness
