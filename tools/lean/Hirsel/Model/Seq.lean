import Hirsel.Model.Core
import Hirsel.Model.Int

namespace Hirsel.Model

instance : HOrd String where
  cmp a b := lexList a.toUTF8.toList b.toUTF8.toList

def listWithCapacity (size : Nat) (cap : UInt64) : Prog (List α) :=
  if fits size cap.toNat then pure [] else throw .capacity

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

/-- `xs` with `v` at an index already checked. -/
def listPut (xs : List α) (i : UInt64) (v : α) : List α :=
  xs.set i.toNat v

def listSet (xs : List α) (i : UInt64) (v : α) : Prog (α × List α) :=
  match xs[i.toNat]? with
  | some old => pure (old, xs.set i.toNat v)
  | none => throw .bounds

def listPush (size : Nat) (xs : List α) (v : α) : Prog (List α) :=
  if fits size (xs.length + 1) then pure (xs ++ [v])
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

def listAppend (size : Nat) (xs ys : List α) : Prog (List α) :=
  if fits size (xs.length + ys.length) then pure (xs ++ ys)
  else throw .capacity

def listFill (size : Nat) (xs : List α) (count : UInt64) (v : α) : Prog (List α) :=
  if fits size (xs.length + count.toNat) then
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

def listInsert (size : Nat) (xs : List α) (i : UInt64) (v : α) : Prog (List α) :=
  if i.toNat > xs.length then throw .bounds
  else if !fits size (xs.length + 1) then throw .capacity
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

def listReserve (size : Nat) (xs : List α) (additional : UInt64) : Prog (List α) :=
  if fits size (xs.length + additional.toNat) then pure xs
  else throw .capacity

/-- Reserving `more` places after `used`: `r` says which requests memory refuses. -/
def tryReserve (size used : Nat) (more : UInt64) (r : Refusals) : Except Capacity Unit × Refusals :=
  if more == 0 then (.ok (), r)
  else
    let next := { r with step := r.step + 1 }
    if !fits size (used + more.toNat) || r.refuse r.step then
      (.error ⟨r.req r.step, r.avail r.step⟩, next)
    else (.ok (), next)

def listStartsWithAt [BEq α] (xs : List α) (atIdx : UInt64) (pref : List α) : Bool :=
  atIdx.toNat + pref.length ≤ xs.length && (xs.drop atIdx.toNat).take pref.length == pref

def findByteAux (needle : UInt8) (idx : Nat) : List UInt8 → Option UInt64
  | [] => none
  | b :: bs => if b == needle then some idx.toUInt64 else findByteAux needle (idx + 1) bs

def listFindByte (xs : List UInt8) (lo hi : UInt64) (needle : UInt8) : Prog (Option UInt64) :=
  if lo.toNat ≤ hi.toNat ∧ hi.toNat ≤ xs.length then
    pure (findByteAux needle lo.toNat ((xs.drop lo.toNat).take (hi.toNat - lo.toNat)))
  else throw .bounds

def compareBytes (a b : List UInt8) : Order :=
  lexList a b

def readLeAux : List UInt8 → Nat → UInt64
  | [], _ => 0
  | b :: bs, shift => (b.toUInt64 <<< shift.toUInt64) ||| readLeAux bs (shift + 8)

def readBeAux : List UInt8 → UInt64 → UInt64
  | [], acc => acc
  | b :: bs, acc => readBeAux bs ((acc <<< 8) ||| b.toUInt64)

def encodeLeAux (u : UInt64) : Nat → List UInt8
  | 0 => []
  | k + 1 => u.toUInt8 :: encodeLeAux (u >>> 8) k

def encodeBeAux (u : UInt64) (n : Nat) : List UInt8 :=
  (encodeLeAux u n).reverse

def wordLe [HInt α] (bs : List UInt8) (atIdx : UInt64) : Prog α :=
  let w := HInt.bits α / 8
  if atIdx.toNat + w ≤ bs.length then
    let chunk := (bs.drop atIdx.toNat).take w
    pure (HInt.ofU64Bits (readLeAux chunk 0))
  else throw .bounds

def wordBe [HInt α] (bs : List UInt8) (atIdx : UInt64) : Prog α :=
  let w := HInt.bits α / 8
  if atIdx.toNat + w ≤ bs.length then
    let chunk := (bs.drop atIdx.toNat).take w
    pure (HInt.ofU64Bits (readBeAux chunk 0))
  else throw .bounds

def putWordLe [HInt α] (bs : List UInt8) (x : α) : Prog (List UInt8) :=
  let w := HInt.bits α / 8
  if fits 1 (bs.length + w) then
    pure (bs ++ encodeLeAux (HInt.toU64Bits x) w)
  else throw .capacity

def putWordBe [HInt α] (bs : List UInt8) (x : α) : Prog (List UInt8) :=
  let w := HInt.bits α / 8
  if fits 1 (bs.length + w) then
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

/-- Core only makes text from bytes it has checked; anything else is a failure here. -/
def stringOfBytes (bs : List UInt8) : Prog String :=
  match String.fromUTF8? (ByteArray.mk bs.toArray) with
  | some s => pure s
  | none => throw .fail

def stringWithCapacity (cap : UInt64) : Prog String :=
  if fits 1 cap.toNat then pure ""
  else throw .capacity

def stringReserve (s : String) (additional : UInt64) : Prog String :=
  if fits 1 (s.utf8ByteSize + additional.toNat) then pure s
  else throw .capacity

def stringClear (_s : String) : String := ""

def stringPush (s t : String) : Prog String :=
  if fits 1 (s.utf8ByteSize + t.utf8ByteSize) then pure (s ++ t)
  else throw .capacity

def stringPushChar (s : String) (c : Char) : Prog String :=
  if fits 1 (s.utf8ByteSize + c.utf8Size) then pure (s.push c)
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

instance [HOrd α] : HOrd (Inline α n) where
  cmp a b := lexList a.data b.data

def inlineRepeat (n : Nat) (x : α) : Inline α n :=
  ⟨List.replicate n x⟩

def inlineIdx (xs : Inline α n) (i : UInt64) : Prog α :=
  listIdx xs.data i

def inlinePut (xs : Inline α n) (i : UInt64) (v : α) : Inline α n :=
  ⟨listPut xs.data i v⟩

def inlineAsList (xs : Inline α n) : List α :=
  xs.data

def inlineFromBytes (n : Nat) (bs : List UInt8) : Option (Inline UInt8 n) :=
  if bs.length == n then some ⟨bs⟩ else none

end Hirsel.Model
