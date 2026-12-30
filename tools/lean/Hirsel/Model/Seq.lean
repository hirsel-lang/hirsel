import Hirsel.Model.Core
import Hirsel.Model.Int

namespace Hirsel.Model

def fitsBytes (len : Nat) (elemSize : Nat) : Bool :=
  elemSize == 0 || len * elemSize < MAX_BYTES

def listNew : List α := []

def listWithCapacity (α : Type) [ByteSize α] (cap : UInt64) : Prog (List α) :=
  if fitsBytes cap.toNat (ByteSize.size α) then pure []
  else throw .capacity

def listLen (xs : List α) : UInt64 :=
  xs.length.toUInt64

def listIsEmpty (xs : List α) : Bool :=
  xs.isEmpty

def listGet (xs : List α) (i : UInt64) : Option α :=
  xs[i.toNat]?

def listIdx (xs : List α) (i : UInt64) : Prog α :=
  match xs[i.toNat]? with
  | some v => pure v
  | none => throw .bounds

def listAssignIdx (xs : List α) (i : UInt64) (v : α) : Prog (List α) :=
  if i.toNat < xs.length then pure (xs.set i.toNat v)
  else throw .bounds

def listSet (xs : List α) (i : UInt64) (v : α) : Prog (α × List α) :=
  match xs[i.toNat]? with
  | some old => pure (old, xs.set i.toNat v)
  | none => throw .bounds

def listPush [ByteSize α] (xs : List α) (v : α) : Prog (List α) :=
  if fitsBytes (xs.length + 1) (ByteSize.size α) then pure (xs ++ [v])
  else throw .capacity

def listPop (xs : List α) : Option α × List α :=
  match xs.reverse with
  | [] => (none, [])
  | last :: initRev => (some last, initRev.reverse)

def listClear (_xs : List α) : List α := []

def listTruncate (xs : List α) (n : UInt64) : List α :=
  xs.take n.toNat

def listSlice (xs : List α) (lo hi : UInt64) : Prog (List α) :=
  if lo.toNat ≤ hi.toNat ∧ hi.toNat ≤ xs.length then
    pure ((xs.drop lo.toNat).take (hi.toNat - lo.toNat))
  else throw .bounds

def listAppend [ByteSize α] (xs ys : List α) : Prog (List α) :=
  if fitsBytes (xs.length + ys.length) (ByteSize.size α) then pure (xs ++ ys)
  else throw .capacity

def listFill [ByteSize α] (xs : List α) (count : UInt64) (v : α) : Prog (List α) :=
  if fitsBytes (xs.length + count.toNat) (ByteSize.size α) then
    pure (xs ++ List.replicate count.toNat v)
  else throw .capacity

def listFillSlice (dst : List α) (atIdx count : UInt64) (v : α) : Prog (List α) :=
  if atIdx.toNat + count.toNat ≤ dst.length then
    pure (dst.take atIdx.toNat ++ List.replicate count.toNat v ++ dst.drop (atIdx.toNat + count.toNat))
  else throw .bounds

def listCopyFromSlice (dst : List α) (atIdx : UInt64) (src : List α) : Prog (List α) :=
  if atIdx.toNat + src.length ≤ dst.length then
    pure (dst.take atIdx.toNat ++ src ++ dst.drop (atIdx.toNat + src.length))
  else throw .bounds

def listCopyWithin (xs : List α) (src dst count : UInt64) : Prog (List α) :=
  if src.toNat + count.toNat ≤ xs.length ∧ dst.toNat + count.toNat ≤ xs.length then
    let chunk := (xs.drop src.toNat).take count.toNat
    pure (xs.take dst.toNat ++ chunk ++ xs.drop (dst.toNat + count.toNat))
  else throw .bounds

def listInsert [ByteSize α] (xs : List α) (i : UInt64) (v : α) : Prog (List α) :=
  if i.toNat > xs.length then throw .bounds
  else if !fitsBytes (xs.length + 1) (ByteSize.size α) then throw .capacity
  else pure (xs.take i.toNat ++ [v] ++ xs.drop i.toNat)

def listRemove (xs : List α) (i : UInt64) : Prog (α × List α) :=
  match xs[i.toNat]? with
  | some old => pure (old, xs.take i.toNat ++ xs.drop (i.toNat + 1))
  | none => throw .bounds

def listSwapRemove (xs : List α) (i : UInt64) : Prog (α × List α) :=
  match xs[i.toNat]? with
  | none => throw .bounds
  | some old =>
    if i.toNat + 1 == xs.length then
      pure (old, xs.take i.toNat)
    else
      match xs.reverse with
      | [] => throw .bounds
      | last :: initRev =>
        pure (old, initRev.reverse.set i.toNat last)

def listSwap (xs : List α) (i j : UInt64) : Prog (List α) :=
  match xs[i.toNat]?, xs[j.toNat]? with
  | some vi, some vj => pure ((xs.set i.toNat vj).set j.toNat vi)
  | _, _ => throw .bounds

def listReserve [ByteSize α] (xs : List α) (additional : UInt64) : Prog (List α) :=
  if fitsBytes (xs.length + additional.toNat) (ByteSize.size α) then pure xs
  else throw .capacity

def listTryReserve [ByteSize α] (xs : List α) (additional : UInt64) (r : Refusals) :
    Prog (Except Capacity Unit × List α × Refusals) :=
  if additional == 0 then
    pure (.ok (), xs, r)
  else
    let next := { r with step := r.step + 1 }
    if !fitsBytes (xs.length + additional.toNat) (ByteSize.size α) || r.refuse r.step then
      pure (.error (Capacity.mk (r.req r.step) (r.avail r.step)), xs, next)
    else
      pure (.ok (), xs, next)

def listStartsWithAt [BEq α] (xs : List α) (atIdx : UInt64) (pref : List α) : Bool :=
  atIdx.toNat + pref.length ≤ xs.length && (xs.drop atIdx.toNat).take pref.length == pref

private def findByteAux (needle : UInt8) (idx : Nat) : List UInt8 → Option UInt64
  | [] => none
  | b :: bs => if b == needle then some idx.toUInt64 else findByteAux needle (idx + 1) bs

def listFindByte (xs : List UInt8) (lo hi : UInt64) (needle : UInt8) : Prog (Option UInt64) :=
  if lo.toNat ≤ hi.toNat ∧ hi.toNat ≤ xs.length then
    pure (findByteAux needle lo.toNat ((xs.drop lo.toNat).take (hi.toNat - lo.toNat)))
  else throw .bounds

def compareBytes (a b : List UInt8) : Order :=
  lexList a b

private def readLeAux : List UInt8 → Nat → UInt64
  | [], _ => 0
  | b :: bs, shift => (b.toUInt64 <<< shift.toUInt64) ||| readLeAux bs (shift + 8)

private def readBeAux : List UInt8 → UInt64 → UInt64
  | [], acc => acc
  | b :: bs, acc => readBeAux bs ((acc <<< 8) ||| b.toUInt64)

private def encodeLeAux (u : UInt64) : Nat → List UInt8
  | 0 => []
  | k + 1 => u.toUInt8 :: encodeLeAux (u >>> 8) k

private def encodeBeAux (u : UInt64) (n : Nat) : List UInt8 :=
  (encodeLeAux u n).reverse

def wordLe (α : Type) [HInt α] (bs : List UInt8) (atIdx : UInt64) : Prog α :=
  let w := HInt.bits α / 8
  if atIdx.toNat + w ≤ bs.length then
    let chunk := (bs.drop atIdx.toNat).take w
    pure (HInt.ofU64Bits (readLeAux chunk 0))
  else throw .bounds

def wordBe (α : Type) [HInt α] (bs : List UInt8) (atIdx : UInt64) : Prog α :=
  let w := HInt.bits α / 8
  if atIdx.toNat + w ≤ bs.length then
    let chunk := (bs.drop atIdx.toNat).take w
    pure (HInt.ofU64Bits (readBeAux chunk 0))
  else throw .bounds

def putWordLe [HInt α] (bs : List UInt8) (x : α) : Prog (List UInt8) :=
  let w := HInt.bits α / 8
  if fitsBytes (bs.length + w) 1 then
    pure (bs ++ encodeLeAux (HInt.toU64Bits x) w)
  else throw .capacity

def putWordBe [HInt α] (bs : List UInt8) (x : α) : Prog (List UInt8) :=
  let w := HInt.bits α / 8
  if fitsBytes (bs.length + w) 1 then
    pure (bs ++ encodeBeAux (HInt.toU64Bits x) w)
  else throw .capacity

def setWordLe [HInt α] (bs : List UInt8) (atIdx : UInt64) (x : α) : Prog (List UInt8) :=
  let w := HInt.bits α / 8
  if atIdx.toNat + w ≤ bs.length then
    let enc := encodeLeAux (HInt.toU64Bits x) w
    pure (bs.take atIdx.toNat ++ enc ++ bs.drop (atIdx.toNat + w))
  else throw .bounds

def setWordBe [HInt α] (bs : List UInt8) (atIdx : UInt64) (x : α) : Prog (List UInt8) :=
  let w := HInt.bits α / 8
  if atIdx.toNat + w ≤ bs.length then
    let enc := encodeBeAux (HInt.toU64Bits x) w
    pure (bs.take atIdx.toNat ++ enc ++ bs.drop (atIdx.toNat + w))
  else throw .bounds

def stringAsBytes (s : String) : List UInt8 :=
  s.toUTF8.toList

def stringIntoBytes (s : String) : List UInt8 :=
  s.toUTF8.toList

def stringByteLen (s : String) : UInt64 :=
  s.utf8ByteSize.toUInt64

def stringIsEmpty (s : String) : Bool :=
  s.isEmpty

def stringFromUtf8 (bs : List UInt8) : Except (List UInt8) String :=
  match String.fromUTF8? (ByteArray.mk bs.toArray) with
  | some s => .ok s
  | none => .error bs

def stringViewUtf8 (bs : List UInt8) : Option String :=
  String.fromUTF8? (ByteArray.mk bs.toArray)

def stringWithCapacity (cap : UInt64) : Prog String :=
  if fitsBytes cap.toNat 1 then pure ""
  else throw .capacity

def stringReserve (s : String) (additional : UInt64) : Prog String :=
  if fitsBytes (s.utf8ByteSize + additional.toNat) 1 then pure s
  else throw .capacity

def stringClear (_s : String) : String := ""

def stringPush (s t : String) : Prog String :=
  if fitsBytes (s.utf8ByteSize + t.utf8ByteSize) 1 then pure (s ++ t)
  else throw .capacity

def stringPushChar (s : String) (c : Char) : Prog String :=
  if fitsBytes (s.utf8ByteSize + c.utf8Size) 1 then pure (s.push c)
  else throw .capacity

def stringSlice (s : String) (lo hi : UInt64) : Prog String :=
  let bs := s.toUTF8.toList
  if lo.toNat ≤ hi.toNat ∧ hi.toNat ≤ bs.length then
    let pre := bs.take lo.toNat
    let mid := (bs.drop lo.toNat).take (hi.toNat - lo.toNat)
    match String.fromUTF8? (ByteArray.mk pre.toArray), String.fromUTF8? (ByteArray.mk mid.toArray) with
    | some _, some out => pure out
    | _, _ => throw .bounds
  else throw .bounds

def stringTruncate (s : String) (n : UInt64) : Prog String :=
  let bs := s.toUTF8.toList
  if n.toNat > bs.length then throw .bounds
  else
    match String.fromUTF8? (ByteArray.mk (bs.take n.toNat).toArray) with
    | some out => pure out
    | none => throw .bounds

structure Inline (α : Type) (n : Nat) where
  data : List α
  deriving DecidableEq, Repr

instance [ByteSize α] : ByteSize (Inline α n) where
  size := n * ByteSize.size α

instance [WellFormed α] : WellFormed (Inline α n) where
  wf xs := xs.data.length = n ∧ ∀ x ∈ xs.data, WellFormed.wf x

instance [HOrd α] : HOrd (Inline α n) where
  cmp a b := lexList a.data b.data

def inlineRepeat (n : Nat) (x : α) : Inline α n :=
  ⟨List.replicate n x⟩

def inlineIdx (xs : Inline α n) (i : UInt64) : Prog α :=
  listIdx xs.data i

def inlineAssignIdx (xs : Inline α n) (i : UInt64) (v : α) : Prog (Inline α n) := do
  let next ← listAssignIdx xs.data i v
  pure ⟨next⟩

def inlineAsList (xs : Inline α n) : List α :=
  xs.data

def inlineFromBytes (n : Nat) (bs : List UInt8) : Option (Inline UInt8 n) :=
  if bs.length == n then some ⟨bs⟩ else none

end Hirsel.Model
