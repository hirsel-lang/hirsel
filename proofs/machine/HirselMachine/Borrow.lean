import HirselMachine.Access
import CheckedIR.Borrow
import HirselMachine.Refinement

namespace HirselMachine
open CheckedIR X86 X86.User

/-- Only the two live header fields and the logical length, never the capacity.
An empty list does not constrain the data pointer. -/
structure Borrowed (M : Host) (m : Contents) (header data : U64) (xs : List Byte) : Prop where
  aligned : header.toNat % 8 = 0
  low : header.toNat + 16 ≤ 2 ^ 47
  ptr : PointsTo M.space M.footprint m .read header.toNat data.toBytes
  len : PointsTo M.space M.footprint m .read (header.toNat + 8) (Bits.ofNat 64 xs.length).toBytes
  extent : xs ≠ [] → data.toNat + xs.length ≤ 2 ^ 47
  bytes : PointsTo M.space M.footprint m .read data.toNat xs

def byteArgs (header : UInt64) (byte : Byte) : List UInt64 :=
  [header, UInt64.ofNat byte.toNat]

/-- A finite derivation from the checked entry block and a finite execution from every
matching caller. The schedule can depend on contents, never on a particular placement. -/
def Scans (b : EvidenceBundle) (selector result : String) (code : List Byte) : Prop :=
  result = "u64" ∧ ∃ ev, Decode.findDefinition b selector = .ok ev ∧
  Borrow.valid ev selector = true ∧
  ∀ (xs : List Byte) (byte : Byte), xs.length ≤ 2 ^ 47 →
    Borrow.Returns ev.body xs (xs.idxOf byte) 0 (Borrow.initial byte) ∧
    ∃ steps, ∀ (M : Host) (base sp back : U64) (header : UInt64) (data : U64)
      (regs : Regs) (m : Contents),
      Entry M code base sp back (byteArgs header byte) regs m →
      Borrowed M m header.toBitVec data xs →
      Bounded M base code ⟨header.toBitVec, data, xs.length, sp⟩ steps
        (Returned sp back (BitVec.ofNat 64 (xs.idxOf byte)) scratchRegs regs m) regs m

end HirselMachine
