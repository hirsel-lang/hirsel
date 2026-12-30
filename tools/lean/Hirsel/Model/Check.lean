import Hirsel.Model.Seq

/-! XXH3-64 with seed zero and the default secret, over byte lists. -/

namespace Hirsel.Model

def xxhWord (bs : List UInt8) (start : Nat) : UInt64 :=
  readLeAux ((bs.drop start).take 8) 0

def xxhWord32 (bs : List UInt8) (start : Nat) : UInt64 :=
  readLeAux ((bs.drop start).take 4) 0

def xxhByte (bs : List UInt8) (i : Nat) : UInt64 :=
  (bs.getD i 0).toUInt64

def xxhFold (x y : UInt64) : UInt64 :=
  let (hi, lo) := mulWide x y
  hi ^^^ lo

def xxhAvalanche (x : UInt64) : UInt64 :=
  let z := (x ^^^ (x >>> 37)) * 0x165667919e3779f9
  z ^^^ (z >>> 32)

def xxhMix (bs : List UInt8) (start : Nat) (key : UInt64 × UInt64) : UInt64 :=
  xxhFold (xxhWord bs start ^^^ key.1) (xxhWord bs (start + 8) ^^^ key.2)

def xxhFirstKeys : List (UInt64 × UInt64) :=
  [ (0xbe4ba423396cfeb8, 0x1cad21f72c81017c), (0xdb979083e96dd4de, 0x1f67b3b7a4a44072),
    (0x78e5c0cc4ee679cb, 0x2172ffcc7dd05a82), (0x8e2443f7744608b8, 0x4c263a81e69035e0),
    (0xcb00c391bb52283c, 0xa32e531b8b65d088), (0x4ef90da297486471, 0xd8acdea946ef1938),
    (0x3f349ce33f76faa8, 0x1d4f0bc7c7bbdcf9), (0x3159b4cd4be0518a, 0x647378d9c97e9fc8) ]

def xxhMoreKeys : List (UInt64 × UInt64) :=
  [ (0x81017cbe4ba42339, 0x6dd4de1cad21f72c), (0xa44072db979083e9, 0xe679cb1f67b3b7a4),
    (0xd05a8278e5c0cc4e, 0x4608b82172ffcc7d), (0x9035e08e2443f774, 0x52283c4c263a81e6),
    (0x65d088cb00c391bb, 0x486471a32e531b8b), (0xef19384ef90da297, 0x76faa8d8acdea946),
    (0xbbdcf93f349ce33f, 0xe0518a1d4f0bc7c7) ]

def xxhLastKey : UInt64 × UInt64 := (0x7378d9c97e9fc831, 0xebd33483acc5ea64)

/-- Adds the mix of the 16 bytes at each place, with one key each. -/
def xxhMixes (bs : List UInt8) (sum : UInt64) (rows : List (Nat × (UInt64 × UInt64))) : UInt64 :=
  rows.foldl (fun sum row => sum + xxhMix bs row.1 row.2) sum

/-- The places of up to 128 bytes, from both ends towards the middle. -/
def xxhEnds (n : Nat) : List Nat :=
  (List.range ((n + 31) / 32)).flatMap fun i => [16 * i, n - 16 * (i + 1)]

def xxhShortHash (bs : List UInt8) : UInt64 :=
  let n := bs.length
  let size := n.toUInt64
  if n = 0 then 0x2d06800538d394c2
  else if n < 4 then
    let v := (xxhByte bs 0 <<< 16) ||| (xxhByte bs (n / 2) <<< 24) ||| (size <<< 8)
      ||| xxhByte bs (n - 1)
    let a := (v ^^^ 0x87275a9b) * 0xc2b2ae3d27d4eb4f
    let b := (a ^^^ (a >>> 29)) * 0x165667b19e3779f9
    b ^^^ (b >>> 32)
  else if n ≤ 8 then
    let k := ((xxhWord32 bs 0 <<< 32) ||| xxhWord32 bs (n - 4)) ^^^ 0xc73ab174c5ecd5a2
    let r := k ^^^ ((k <<< 49) ||| (k >>> 15)) ^^^ ((k <<< 24) ||| (k >>> 40))
    let u := r * 0x9fb21c651e98df25
    let v := (u ^^^ ((u >>> 35) + size)) * 0x9fb21c651e98df25
    v ^^^ (v >>> 28)
  else if n ≤ 16 then
    let lo := xxhWord bs 0 ^^^ 0x6782737bea4239b9
    let hi := xxhWord bs (n - 8) ^^^ 0xaf56bc3b0996523a
    xxhAvalanche (size + readBeAux (encodeLeAux lo 8) 0 + hi + xxhFold lo hi)
  else
    let sum := size * 0x9e3779b185ebca87
    if n ≤ 128 then xxhAvalanche (xxhMixes bs sum ((xxhEnds n).zip xxhFirstKeys))
    else
      let first := xxhMixes bs sum (((List.range 8).map (16 * ·)).zip xxhFirstKeys)
      let rest := ((List.range (n / 16 - 8)).map (128 + 16 * ·)).zip xxhMoreKeys
      xxhAvalanche (xxhMixes bs (xxhAvalanche first) (rest ++ [(n - 16, xxhLastKey)]))

def xxh3Short (bs : List UInt8) : Prog UInt64 :=
  if bs.length ≤ 240 then pure (xxhShortHash bs) else throw .bounds

def xxh3ShortInline (bs : List UInt8) (n : UInt64) : Prog UInt64 :=
  if n.toNat ≤ 240 then pure (xxhShortHash (bs.take n.toNat)) else throw .bounds

/-- One 64-byte stripe of `bs` at `start`, under the secret window at `offset`. -/
def xxhStripe (bs key : List UInt8) (acc : List UInt64) (start offset : Nat) : List UInt64 :=
  acc.mapIdx fun j (a : UInt64) =>
    let k : UInt64 := xxhWord bs (start + 8 * j) ^^^ xxhWord key (offset + 8 * j)
    let twin := if j % 2 = 0 then j + 1 else j - 1
    a + xxhWord bs (start + 8 * twin) + (k &&& (0xffffffff : UInt64)) * (k >>> (32 : UInt64))

def xxhStripes (bs key : List UInt8) (acc : List UInt64) (start offset count : Nat) : List UInt64 :=
  (List.range count).foldl
    (fun acc i => xxhStripe bs key acc (start + 64 * i) (offset + 8 * i)) acc

def xxh3Stripes (acc : List UInt64) (bs : List UInt8) (key : Inline UInt8 192) (offset : UInt64) :
    Prog (List UInt64) :=
  let count := bs.length / 64
  if bs.length % 64 = 0 ∧ offset.toNat ≤ 128 ∧ count ≤ (128 - offset.toNat) / 8 + 1 then
    pure (xxhStripes bs key.data acc 0 offset.toNat count)
  else throw .bounds

def xxh3Stripe (acc : List UInt64) (bs : Inline UInt8 64) (key : Inline UInt8 192)
    (offset : UInt64) : Prog (List UInt64) :=
  xxh3Stripes acc bs.data key offset

def xxhScramble (key : List UInt8) (acc : List UInt64) : List UInt64 :=
  acc.mapIdx fun j (a : UInt64) => (a ^^^ (a >>> 47) ^^^ xxhWord key (128 + 8 * j)) * 0x9e3779b1

def xxh3Blocks (acc : List UInt64) (bs : List UInt8) (key : Inline UInt8 192) :
    Prog (List UInt64) :=
  if bs.length % 1024 = 0 then
    pure ((List.range (bs.length / 1024)).foldl
      (fun acc i => xxhScramble key.data (xxhStripes bs key.data acc (1024 * i) 0 16)) acc)
  else throw .bounds

end Hirsel.Model
