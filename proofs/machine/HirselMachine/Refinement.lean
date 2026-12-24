import CheckedIR.TypedClaim
import HirselMachine.Run

/-! What it means for machine code to replace a checked scalar definition, under Hirsel's internal
x86-64 calling convention. -/

namespace HirselMachine
open X86 X86.User CheckedIR

/-- Exact machine code, and what its author claims of it. -/
structure Candidate where
  bytes : List Byte
  /-- Registers left with any value, besides RAX and RDX. -/
  clobbers : List Gpr
  /-- Instructions executed, the return included. -/
  steps : List UInt64 → Nat

/-- One `u64` argument in each. -/
def argumentRegs : List Gpr := [.rdi, .rsi, .rdx, .rcx, .r8, .r9]

/-- Registers that no caller reads after a call. R11 is left out: Hirsel's compiler may read it. -/
def scratchRegs : List Gpr := [.rcx, .rsi, .rdi, .r8, .r9, .r10]

/-- A caller enters `bytes`, placed at `base`. `sp` holds the return address `back`. Nothing is
said of any other memory, and nothing is assumed to be writable. -/
structure Entry (M : Host) (bytes : List Byte) (base sp back : U64) (args : List UInt64)
    (r : Regs) (m : Contents) : Prop where
  ordinary : Ordinary M.config r
  code : PointsTo M.space M.footprint m .execute base.toNat bytes
  codeLow : base.toNat + bytes.length < 2 ^ 47
  rip : r.rip = base
  rsp : r.gpr.get .rsp = sp
  aligned : sp.toNat % 8 = 0
  stackLow : sp.toNat < 2 ^ 47
  returnAddress : PointsTo M.space M.footprint m .read sp.toNat back.toBytes
  backLow : back.toNat < 2 ^ 47
  arguments : ∀ (i : Nat) (x : UInt64), args[i]? = some x →
    ∃ g, argumentRegs[i]? = some g ∧ r.gpr.get g = x.toBitVec

/-- The code returned `value` and no failure, and left everything else as a caller needs it. -/
structure Returned (sp back value : U64) (clobbers : List Gpr) (r : Regs) (m : Contents)
    (r' : Regs) (m' : Contents) : Prop where
  rip : r'.rip = back
  rsp : r'.gpr.get .rsp = sp + 8#64
  result : r'.gpr.get .rax = value
  /-- Hirsel's status register. Zero is no failure. -/
  status : r'.gpr.get .rdx = 0#64
  kept : ∀ g, g ∉ .rax :: .rdx :: .rsp :: clobbers → r'.gpr.get g = r.gpr.get g
  direction : r'.flags.df = r.flags.df
  memory : m' = m
  /-- Beyond the integer registers, RIP, the flags and RF, nothing changed. -/
  rest : ∃ a, r' = reg r a

/-- `c` may stand in for the definition that `b` holds for `selector`, of `arity` `u64` parameters.
For all arguments the checked IR validates and returns a value, and from every entry `c` returns
that value. -/
structure Candidate.Refines (c : Candidate) (b : EvidenceBundle) (selector : String) (arity : Nat)
    (result : String) : Prop where
  fits : arity ≤ argumentRegs.length
  scratch : ∀ g ∈ c.clobbers, g ∈ scratchRegs
  returns : ∀ args : List UInt64, args.length = arity → ∃ ev vb r,
    Decode.findDefinition b selector = .ok ev ∧
    validateDefinition ev selector (List.replicate arity "u64") result = .ok vb ∧
    evalValid vb args = .returned [r] ∧
    ∀ (M : Host) (base sp back : U64) (regs : Regs) (m : Contents),
      Entry M c.bytes base sp back args regs m →
      Exec M (c.steps args) (Returned sp back r.toBitVec c.clobbers regs m) regs m

end HirselMachine
