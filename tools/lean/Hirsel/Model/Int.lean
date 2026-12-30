import Hirsel.Model.Core

namespace Hirsel.Model

class HInt (α : Type) where
  bits : Nat
  signed : Bool
  toInt : α → Int
  ofInt : Int → α
  toU64Bits : α → UInt64
  ofU64Bits : UInt64 → α

def HInt.minVal (α : Type) [HInt α] : Int :=
  if HInt.signed α then -(2 ^ (HInt.bits α - 1) : Int) else 0

def HInt.maxVal (α : Type) [HInt α] : Int :=
  if HInt.signed α then (2 ^ (HInt.bits α - 1) : Int) - 1 else (2 ^ (HInt.bits α) : Int) - 1

def HInt.inRange (α : Type) [HInt α] (n : Int) : Bool :=
  decide (HInt.minVal α ≤ n ∧ n ≤ HInt.maxVal α)

def HInt.mask64 (α : Type) [HInt α] : UInt64 :=
  if HInt.bits α ≥ 64 then 0xffffffffffffffff
  else (1 <<< (HInt.bits α).toUInt64) - 1

instance : HInt UInt8 where
  bits := 8
  signed := false
  toInt x := Int.ofNat x.toNat
  ofInt n := UInt8.ofNat (n % 2 ^ 8).toNat
  toU64Bits x := x.toUInt64
  ofU64Bits u := u.toUInt8

instance : HInt UInt16 where
  bits := 16
  signed := false
  toInt x := Int.ofNat x.toNat
  ofInt n := UInt16.ofNat (n % 2 ^ 16).toNat
  toU64Bits x := x.toUInt64
  ofU64Bits u := u.toUInt16

instance : HInt UInt32 where
  bits := 32
  signed := false
  toInt x := Int.ofNat x.toNat
  ofInt n := UInt32.ofNat (n % 2 ^ 32).toNat
  toU64Bits x := x.toUInt64
  ofU64Bits u := u.toUInt32

instance : HInt UInt64 where
  bits := 64
  signed := false
  toInt x := Int.ofNat x.toNat
  ofInt n := UInt64.ofNat (n % 2 ^ 64).toNat
  toU64Bits x := x
  ofU64Bits u := u

instance : HInt Int8 where
  bits := 8
  signed := true
  toInt x := x.toInt
  ofInt n := Int8.ofInt n
  toU64Bits x := x.toBitVec.toNat.toUInt64
  ofU64Bits u := Int8.ofInt (Int.ofNat (u.toNat % 2 ^ 8))

instance : HInt Int16 where
  bits := 16
  signed := true
  toInt x := x.toInt
  ofInt n := Int16.ofInt n
  toU64Bits x := x.toBitVec.toNat.toUInt64
  ofU64Bits u := Int16.ofInt (Int.ofNat (u.toNat % 2 ^ 16))

instance : HInt Int32 where
  bits := 32
  signed := true
  toInt x := x.toInt
  ofInt n := Int32.ofInt n
  toU64Bits x := x.toBitVec.toNat.toUInt64
  ofU64Bits u := Int32.ofInt (Int.ofNat (u.toNat % 2 ^ 32))

instance : HInt Int64 where
  bits := 64
  signed := true
  toInt x := x.toInt
  ofInt n := Int64.ofInt n
  toU64Bits x := x.toBitVec.toNat.toUInt64
  ofU64Bits u := Int64.ofInt (Int.ofNat u.toNat)

instance [HInt α] : HOrd α where
  cmp a b :=
    if HInt.toInt a < HInt.toInt b then .less
    else if HInt.toInt b < HInt.toInt a then .greater
    else .equal

def add [HInt α] (a b : α) : Prog α :=
  let r := HInt.toInt a + HInt.toInt b
  if HInt.inRange α r then pure (HInt.ofInt r) else throw .overflow

def sub [HInt α] (a b : α) : Prog α :=
  let r := HInt.toInt a - HInt.toInt b
  if HInt.inRange α r then pure (HInt.ofInt r) else throw .overflow

def mul [HInt α] (a b : α) : Prog α :=
  let r := HInt.toInt a * HInt.toInt b
  if HInt.inRange α r then pure (HInt.ofInt r) else throw .overflow

def neg [HInt α] (a : α) : Prog α :=
  let r := -(HInt.toInt a)
  if HInt.inRange α r then pure (HInt.ofInt r) else throw .overflow

def div [HInt α] (a b : α) : Prog α :=
  if HInt.toInt b == 0 then throw .division
  else
    let q := Int.tdiv (HInt.toInt a) (HInt.toInt b)
    if HInt.inRange α q then pure (HInt.ofInt q) else throw .overflow

def rem [HInt α] (a b : α) : Prog α :=
  if HInt.toInt b == 0 then throw .division
  else pure (HInt.ofInt (Int.tmod (HInt.toInt a) (HInt.toInt b)))

def shl [HInt α] (a b : α) : Prog α :=
  let s := HInt.toInt b
  if s < 0 ∨ s ≥ Int.ofNat (HInt.bits α) then throw .overflow
  else pure (HInt.ofU64Bits ((HInt.toU64Bits a <<< s.toNat.toUInt64) &&& HInt.mask64 α))

def shr [HInt α] (a b : α) : Prog α :=
  let s := HInt.toInt b
  if s < 0 ∨ s ≥ Int.ofNat (HInt.bits α) then throw .overflow
  else pure (HInt.ofInt (Int.fdiv (HInt.toInt a) (Int.ofNat (2 ^ s.toNat))))

def bitAnd [HInt α] (a b : α) : α :=
  HInt.ofU64Bits ((HInt.toU64Bits a &&& HInt.toU64Bits b) &&& HInt.mask64 α)

def bitOr [HInt α] (a b : α) : α :=
  HInt.ofU64Bits ((HInt.toU64Bits a ||| HInt.toU64Bits b) &&& HInt.mask64 α)

def bitXor [HInt α] (a b : α) : α :=
  HInt.ofU64Bits ((HInt.toU64Bits a ^^^ HInt.toU64Bits b) &&& HInt.mask64 α)

def bitNot [HInt α] (a : α) : α :=
  HInt.ofU64Bits ((~~~HInt.toU64Bits a) &&& HInt.mask64 α)

def checkedAdd [HInt α] (a b : α) : Option α :=
  let r := HInt.toInt a + HInt.toInt b
  if HInt.inRange α r then some (HInt.ofInt r) else none

def checkedSub [HInt α] (a b : α) : Option α :=
  let r := HInt.toInt a - HInt.toInt b
  if HInt.inRange α r then some (HInt.ofInt r) else none

def checkedMul [HInt α] (a b : α) : Option α :=
  let r := HInt.toInt a * HInt.toInt b
  if HInt.inRange α r then some (HInt.ofInt r) else none

def checkedDiv [HInt α] (a b : α) : Option α :=
  if HInt.toInt b == 0 then none
  else
    let q := Int.tdiv (HInt.toInt a) (HInt.toInt b)
    if HInt.inRange α q then some (HInt.ofInt q) else none

def checkedRem [HInt α] (a b : α) : Option α :=
  if HInt.toInt b == 0 then none
  else some (HInt.ofInt (Int.tmod (HInt.toInt a) (HInt.toInt b)))

def wrappingAdd [HInt α] (a b : α) : α :=
  HInt.ofInt (HInt.toInt a + HInt.toInt b)

def wrappingSub [HInt α] (a b : α) : α :=
  HInt.ofInt (HInt.toInt a - HInt.toInt b)

def wrappingMul [HInt α] (a b : α) : α :=
  HInt.ofInt (HInt.toInt a * HInt.toInt b)

def wrappingNeg [HInt α] (a : α) : α :=
  HInt.ofInt (-(HInt.toInt a))

def wrappingShl [HInt α] (a : α) (n : UInt32) : α :=
  let s := (n.toNat % HInt.bits α).toUInt64
  HInt.ofU64Bits ((HInt.toU64Bits a <<< s) &&& HInt.mask64 α)

def wrappingShr [HInt α] (a : α) (n : UInt32) : α :=
  let s := n.toNat % HInt.bits α
  HInt.ofInt (Int.fdiv (HInt.toInt a) (Int.ofNat (2 ^ s)))

def clampToRange (α : Type) [HInt α] (r : Int) : α :=
  if r < HInt.minVal α then HInt.ofInt (HInt.minVal α)
  else if r > HInt.maxVal α then HInt.ofInt (HInt.maxVal α)
  else HInt.ofInt r

def saturatingAdd [HInt α] (a b : α) : α :=
  clampToRange α (HInt.toInt a + HInt.toInt b)

def saturatingSub [HInt α] (a b : α) : α :=
  clampToRange α (HInt.toInt a - HInt.toInt b)

def saturatingMul [HInt α] (a b : α) : α :=
  clampToRange α (HInt.toInt a * HInt.toInt b)

def narrow [HInt α] [HInt β] (a : α) : Prog β :=
  let v := HInt.toInt a
  if HInt.inRange β v then pure (HInt.ofInt v) else throw .overflow

def tryNarrow [HInt α] [HInt β] (a : α) : Option β :=
  let v := HInt.toInt a
  if HInt.inRange β v then some (HInt.ofInt v) else none

def truncate [HInt α] [HInt β] (a : α) : β :=
  HInt.ofInt (HInt.toInt a)

def widen [HInt α] [HInt β] (a : α) : β :=
  HInt.ofInt (HInt.toInt a)

def intAbs [HInt α] (a : α) : Prog α :=
  let r := Int.ofNat (HInt.toInt a).natAbs
  if HInt.inRange α r then pure (HInt.ofInt r) else throw .overflow

def unsignedAbs [HInt α] [HInt β] (a : α) : β :=
  HInt.ofInt (HInt.toInt a).natAbs

def divFloor [HInt α] (a b : α) : Prog α :=
  if HInt.toInt b == 0 then throw .division
  else
    let q := Int.fdiv (HInt.toInt a) (HInt.toInt b)
    if HInt.inRange α q then pure (HInt.ofInt q) else throw .overflow

def divCeil [HInt α] (a b : α) : Prog α :=
  if HInt.toInt b == 0 then throw .division
  else
    let q := -(Int.fdiv (-(HInt.toInt a)) (HInt.toInt b))
    if HInt.inRange α q then pure (HInt.ofInt q) else throw .overflow

def countLeadingAux (bits : Nat) (x : Nat) : Nat → Nat
  | 0 => 0
  | k + 1 =>
    if (x / (2 ^ k)) % 2 == 1 then bits - (k + 1)
    else countLeadingAux bits x k

def leadingZeros [HInt α] (a : α) : UInt32 :=
  let w := HInt.bits α
  let x := (HInt.toU64Bits a).toNat
  if x == 0 then w.toUInt32
  else (countLeadingAux w x w).toUInt32

def countTrailingAux (x : Nat) : Nat → Nat
  | 0 => 0
  | k + 1 =>
    if x % 2 == 1 then 0
    else 1 + countTrailingAux (x / 2) k

def trailingZeros [HInt α] (a : α) : UInt32 :=
  let w := HInt.bits α
  let x := (HInt.toU64Bits a).toNat
  if x == 0 then w.toUInt32
  else (countTrailingAux x w).toUInt32

def countOnesAux (x : Nat) : Nat → Nat
  | 0 => 0
  | k + 1 => (x % 2) + countOnesAux (x / 2) k

def countOnes [HInt α] (a : α) : UInt32 :=
  (countOnesAux (HInt.toU64Bits a).toNat (HInt.bits α)).toUInt32

def ilog2 [HInt α] (a : α) : Option UInt32 :=
  if HInt.toInt a == 0 then none
  else some ((HInt.bits α - 1).toUInt32 - leadingZeros a)

def swapBytesAux (x : Nat) (n : Nat) : Nat → Nat → Nat
  | 0, acc => acc
  | k + 1, acc =>
    let b := (x / (2 ^ ((n - 1 - k) * 8))) % 256
    swapBytesAux x n k (acc + b * (2 ^ (k * 8)))

def swapBytes [HInt α] (a : α) : α :=
  let nBytes := HInt.bits α / 8
  let res := swapBytesAux (HInt.toU64Bits a).toNat nBytes nBytes 0
  HInt.ofU64Bits res.toUInt64

def reverseBitsAux (x : Nat) : Nat → Nat → Nat
  | 0, acc => acc
  | k + 1, acc => reverseBitsAux (x / 2) k (acc * 2 + (x % 2))

def reverseBits [HInt α] (a : α) : α :=
  let res := reverseBitsAux (HInt.toU64Bits a).toNat (HInt.bits α) 0
  HInt.ofU64Bits res.toUInt64

def rotateLeft [HInt α] (a : α) (n : UInt32) : α :=
  let w := HInt.bits α
  let s := n.toNat % w
  if s == 0 then a
  else
    let u := HInt.toU64Bits a
    let hi := (u <<< s.toUInt64) &&& HInt.mask64 α
    let lo := u >>> (w - s).toUInt64
    HInt.ofU64Bits (hi ||| lo)

def rotateRight [HInt α] (a : α) (n : UInt32) : α :=
  let w := HInt.bits α
  let s := n.toNat % w
  if s == 0 then a
  else
    let u := HInt.toU64Bits a
    let lo := u >>> s.toUInt64
    let hi := (u <<< (w - s).toUInt64) &&& HInt.mask64 α
    HInt.ofU64Bits (hi ||| lo)

def mulWide (a b : UInt64) : UInt64 × UInt64 :=
  let prod : Nat := a.toNat * b.toNat
  let hi : UInt64 := (prod / (2 ^ 64)).toUInt64
  let lo : UInt64 := (prod % (2 ^ 64)).toUInt64
  (hi, lo)

def divWide (hi lo d : UInt64) : Option (UInt64 × UInt64) :=
  if hi ≥ d then none
  else
    let num : Nat := hi.toNat * (2 ^ 64) + lo.toNat
    let q := num / d.toNat
    let r := num % d.toNat
    some (q.toUInt64, r.toUInt64)

def addCarry (a b : UInt64) (carry : Bool) : UInt64 × Bool :=
  let s : Nat := a.toNat + b.toNat + (if carry then 1 else 0)
  ((s % (2 ^ 64)).toUInt64, s ≥ 2 ^ 64)

def subBorrow (a b : UInt64) (borrow : Bool) : UInt64 × Bool :=
  let subtrahend : Nat := b.toNat + (if borrow then 1 else 0)
  let under := a.toNat < subtrahend
  let diff := if under then a.toNat + 2 ^ 64 - subtrahend else a.toNat - subtrahend
  (diff.toUInt64, under)

def charFrom (n : UInt32) : Option Char :=
  if h : n.isValidChar then some ⟨n, h⟩ else none

def utf8Len (c : Char) : UInt64 :=
  let n := c.val.toNat
  if n < 0x80 then 1
  else if n < 0x800 then 2
  else if n < 0x10000 then 3
  else 4

def utf8Byte (c : Char) (idx : UInt64) : UInt8 :=
  let n := c.val.toNat
  let len := (utf8Len c).toNat
  let j := idx.toNat
  if len == 1 then n.toUInt8
  else
    let shift := (len - 1 - j) * 6
    let part := n / (2 ^ shift)
    if j == 0 then
      let prefixMask := (0xff00 / (2 ^ len)) % 256
      (prefixMask ||| part).toUInt8
    else
      (0x80 ||| (part % 64)).toUInt8

def isAsciiDigit (b : UInt8) : Bool :=
  b ≥ 48 && b ≤ 57

def asciiDigit (b : UInt8) (radix : UInt32) : Option UInt8 :=
  let d : Nat :=
    if b ≥ 48 && b ≤ 57 then b.toNat - 48
    else
      let low := b ||| 32
      if low ≥ 97 && low ≤ 122 then low.toNat - 87
      else 36
  if d < radix.toNat then some d.toUInt8 else none

def accumulateDigit (v : UInt64) (radix : UInt32) (d : UInt8) (limit : UInt64) : Option UInt64 :=
  let res : Nat := v.toNat * radix.toNat + d.toNat
  if res ≤ limit.toNat then some res.toUInt64 else none

def range [HInt α] (lo hi : α) : List α :=
  let l := HInt.toInt lo
  let h := HInt.toInt hi
  if l < h then
    (List.range (h - l).toNat).map fun i => HInt.ofInt (l + Int.ofNat i)
  else []

def rangeInclusive [HInt α] (lo hi : α) : List α :=
  let l := HInt.toInt lo
  let h := HInt.toInt hi
  if l ≤ h then
    (List.range ((h - l).toNat + 1)).map fun i => HInt.ofInt (l + Int.ofNat i)
  else []

end Hirsel.Model
