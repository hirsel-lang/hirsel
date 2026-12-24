import HirselMachine.Refinement

/-! A state that meets every condition of `Entry`, so that no theorem about entries is empty. -/

namespace HirselMachine
open X86 X86.User X86.Insn

/-- Page 1024 can be read and executed, and page 2048 only read. -/
def space : AddressSpace := .ofFn fun page =>
  if page = 1024 then some ⟨1, true, false, true, none⟩
  else if page = 2048 then some ⟨2, true, false, false, none⟩ else none

/-- `bytes` at 0x400000, and the return address 0x400100 at 0x800800. -/
def memory (bytes : List Byte) : Contents := .ofFn fun a =>
  if a < 8192 then bytes.getD (a - 4096) 0#8
  else if a = 8192 + 2049 then 0x01#8 else if a = 8192 + 2050 then 0x40#8 else 0#8

/-- The thread may write nowhere. -/
def readOnly : Footprint where
  stable _ := True
  writable _ := False
  code a := 4096 ≤ a ∧ a < 8192

def host (h : UserConfig) : Host := ⟨h, space, readOnly⟩

/-- Every register that has no part in the entry holds 7. -/
def user (x : U64) : UserRegs where
  gpr := ((Table.const 7#64).set .rsp 0x800800#64).set .rdi x
  rip := 0x400000#64
  flags := .ofBits 0#64
  systemFlags := .ofBits 0x200#64
  cs := .flatCode64 (.ofBits 0x33#16) 3#2
  ss := .flatData (.ofBits 0x2B#16) 3#2
  es := .null 0#2
  ds := .null 0#2
  fs := .null 0#2
  gs := .null 0#2
  vec := .const 0#512
  mask := .const 0#64
  x87 := .initial
  mxcsr := .initial
  tiles := .initial
  pkru := 0#32
  ssp := 0#64

def regs (h : UserConfig) (x : U64) : Regs := ⟨user x, h.systemRegs 0, .initial⟩

theorem execute_eq {k : Nat} (lt : k < 4096) :
    space.lookup .execute (0x400000 + k) = some (4096 + k) := by
  have page : (0x400000 + k) / 4096 = 1024 := by omega
  simp only [AddressSpace.lookup, space, Table.get_ofFn, pageBytes, page]
  exact congrArg some (show 1 * 4096 + (0x400000 + k) % 4096 = _ by omega)

theorem read_eq {k : Nat} (lt : k < 2048) :
    space.lookup .read (0x800800 + k) = some (8192 + 2048 + k) := by
  have page : (0x800800 + k) / 4096 = 2048 := by omega
  simp only [AddressSpace.lookup, space, Table.get_ofFn, pageBytes, page]
  exact congrArg some (show 2 * 4096 + (0x800800 + k) % 4096 = _ by omega)

/-- Under every setting of the processors and for every argument, a caller can enter the bytes. -/
theorem entry_exists (h : UserConfig) (x : UInt64) {bytes : List Byte} (size : bytes.length ≤ 256) :
    Entry (host h) bytes 0x400000#64 0x800800#64 0x400100#64 [x] (regs h x.toBitVec)
      (memory bytes) where
  ordinary :=
    ⟨⟨rfl, rfl, rfl, rfl, (by decide : nullDataSegments (user 0#64) = true),
      (by decide : (0#64).toNat < 2 ^ 47 - pageBytes)⟩, h.userMode 0, rfl⟩
  code := ⟨fun k b at_k => by
    have lt := (List.getElem?_eq_some_iff.1 at_k).1
    refine ⟨4096 + k, execute_eq (by omega), ?_, ⟨Nat.le_add_right _ _, (by omega : 4096 + k < 8192)⟩⟩
    simp only [memory, Table.get_ofFn]
    rw [ite_eq_left (show 4096 + k < 8192 by omega), Nat.add_sub_cancel_left,
      List.getD_eq_getElem?_getD, at_k]
    rfl⟩
  codeLow := by
    change 0x400000 + bytes.length < 2 ^ 47
    omega
  rip := rfl
  rsp := by simp [regs, user, Table.get_set]
  aligned := rfl
  stackLow := by decide
  returnAddress := ⟨fun k b at_k => by
    have eq : Bits.toBytes 0x400100#64 = [0#8, 1#8, 0x40#8, 0#8, 0#8, 0#8, 0#8, 0#8] := by decide
    rw [eq] at at_k
    have lt : k < 8 := (List.getElem?_eq_some_iff.1 at_k).1
    refine ⟨8192 + 2048 + k, read_eq (by omega), ?_, trivial⟩
    have : k = 0 ∨ k = 1 ∨ k = 2 ∨ k = 3 ∨ k = 4 ∨ k = 5 ∨ k = 6 ∨ k = 7 := by omega
    rcases this with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
      · simp only [memory, Table.get_ofFn]; simpa using at_k⟩
  backLow := by decide
  arguments i y at_i := by
    cases i with
    | zero => cases at_i; exact ⟨.rdi, rfl, by simp [regs, user, Table.get_set]⟩
    | succ i => simp at at_i

/-- One processor and one setting, to close the refutations. They need not describe a real chip. -/
def someCpu : CpuModel where
  vendor := .intel
  cpuid _ _ := ⟨0, 0, 0, 0⟩
  result _ _ _ := 0
  lacksMsr _ := false
  features _ := false
  vmx := .absent

def someConfig : UserConfig where
  lastCore := 0
  cfg := ⟨fun _ => someCpu, ⟨fun _ => 0, fun _ => 0⟩, fun _ => none, fun _ => true, fun _ => .may⟩
  osxsave := false
  rdtsc := true
  fsgsbase := false
  busLockDetect := false
  la57 := false
  lass := false
  linuxGdt := false
  xcr0 := (Xcr0.ofBits 3#64).get (by decide)
  fixedMsr _ := none

end HirselMachine
