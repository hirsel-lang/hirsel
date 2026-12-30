import Hirsel.Model.Core
import Hirsel.Model.Int

namespace Hirsel.Model

instance : HOrd String where
  cmp a b := lexList a.toUTF8.data.toList b.toUTF8.data.toList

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

structure Inline (α : Type) (n : Nat) where
  data : List α
  deriving DecidableEq, Repr

instance [BEq α] : BEq (Inline α n) where
  beq a b := a.data == b.data

def listCopyFromSlice (dst : List α) (atIdx : UInt64) (src : List α) : Prog (List α) :=
  if atIdx.toNat + src.length ≤ dst.length then
    pure (dst.take atIdx.toNat ++ src ++ dst.drop (atIdx.toNat + src.length))
  else throw .bounds

def listCopyWithin (xs : List α) (src dst count : UInt64) : Prog (List α) :=
  if src.toNat + count.toNat ≤ xs.length ∧ dst.toNat + count.toNat ≤ xs.length then
    let chunk := (xs.drop src.toNat).take count.toNat
    pure (xs.take dst.toNat ++ chunk ++ xs.drop (dst.toNat + count.toNat))
  else throw .bounds

/-- The first `count` elements of `src`, written over `dst` from `atIdx`. -/
def listCopyFirst (dst : List α) (atIdx : UInt64) (src : Inline α n) (count : UInt64) :
    Prog (List α) :=
  if count.toNat ≤ src.data.length then listCopyFromSlice dst atIdx (src.data.take count.toNat)
  else throw .bounds

def listInsert (size : Nat) (xs : List α) (i : UInt64) (v : α) : Prog (List α) :=
  if i.toNat > xs.length then throw .bounds
  else if !fits size (xs.length + 1) then throw .capacity
  else pure (xs.take i.toNat ++ [v] ++ xs.drop i.toNat)

def listRemove (xs : List α) (i : UInt64) : Prog (α × List α) :=
  match xs[i.toNat]? with
  | some old => pure (old, xs.take i.toNat ++ xs.drop (i.toNat + 1))
  | none => throw .bounds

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

/-- Entering `bound bytes`: whether memory grants the bytes, and the error when it doesn't. -/
def enterBound (r : Refusals) : Bool × Capacity × Refusals :=
  (!r.refuse r.step, ⟨r.req r.step, r.avail r.step⟩, { r with step := r.step + 1 })

/-- Whether this build records profiling marks, which no value decides. -/
def observed (r : Refusals) : Bool × Refusals :=
  (r.refuse r.step, { r with step := r.step + 1 })

/-- A `prof.Word` holds its number when the build records marks, and otherwise reads as zero. -/
def observedWord (id : UInt64) (r : Refusals) : UInt64 × Refusals :=
  let (on, next) := observed r
  (if on then id else 0, next)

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
  s.toUTF8.data.toList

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

def stringReserve (s : String) (additional : UInt64) : Prog String :=
  if fits 1 (s.utf8ByteSize + additional.toNat) then pure s
  else throw .capacity

def stringPush (s t : String) : Prog String :=
  if fits 1 (s.utf8ByteSize + t.utf8ByteSize) then pure (s ++ t)
  else throw .capacity

def stringPushChar (s : String) (c : Char) : Prog String :=
  if fits 1 (s.utf8ByteSize + c.utf8Size) then pure (s.push c)
  else throw .capacity

def stringSlice (s : String) (lo hi : UInt64) : Prog String :=
  let bs := s.toUTF8.data.toList
  if lo.toNat ≤ hi.toNat ∧ hi.toNat ≤ bs.length then
    let pre := bs.take lo.toNat
    let mid := (bs.drop lo.toNat).take (hi.toNat - lo.toNat)
    match String.fromUTF8? (ByteArray.mk pre.toArray), String.fromUTF8? (ByteArray.mk mid.toArray) with
    | some _, some out => pure out
    | _, _ => throw .bounds
  else throw .bounds

def stringTruncate (s : String) (n : UInt64) : Prog String :=
  let bs := s.toUTF8.data.toList
  if n.toNat > bs.length then throw .bounds
  else
    match String.fromUTF8? (ByteArray.mk (bs.take n.toNat).toArray) with
    | some out => pure out
    | none => throw .bounds

/-- An integer in `base`, with zeros up to `width` places counting the sign. -/
def textOfInt [HInt α] (width base : Nat) (upper : Bool) (a : α) : String :=
  let n := HInt.toInt a
  let sign := if n < 0 then ['-'] else []
  let digits := Nat.toDigits base n.natAbs
  let digits := if upper then digits.map Char.toUpper else digits
  String.ofList (sign ++ List.replicate (width - (sign.length + digits.length)) '0' ++ digits)

def textOfBool (b : Bool) : String :=
  if b then "true" else "false"

def textOfChar (c : Char) : String :=
  String.singleton c

def textOfHex (bs : List UInt8) : String :=
  String.ofList (bs.flatMap fun b => [Nat.digitChar (b.toNat / 16), Nat.digitChar (b.toNat % 16)])

def textPadded (before after : Nat) (s : String) : String :=
  String.ofList (List.replicate before ' ') ++ s ++ String.ofList (List.replicate after ' ')

def textAlignLeft (width : Nat) (s : String) : String :=
  textPadded 0 (width - s.length) s

def textAlignRight (width : Nat) (s : String) : String :=
  textPadded (width - s.length) 0 s

def textAlignCenter (width : Nat) (s : String) : String :=
  let pad := width - s.length
  textPadded (pad / 2) (pad - pad / 2) s

/-- The pieces of an interpolated text, sized together before any is written. -/
def formatText (parts : List String) : Prog String :=
  if fits 1 (String.join parts).utf8ByteSize then pure (String.join parts) else throw .capacity

def formatBytes (parts : List (List UInt8)) : Prog (List UInt8) :=
  if fits 1 parts.flatten.length then pure parts.flatten else throw .capacity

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
