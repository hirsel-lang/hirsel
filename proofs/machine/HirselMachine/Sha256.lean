/-! SHA-256 (FIPS 180-4) for a message of bytes, small enough for the kernel to run. -/

namespace HirselMachine.Sha256

abbrev W := BitVec 32

def k : List W := [
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2]

def initial : List W := [
  0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]

/-- The message, a one bit, zeros, and the length in bits, in 64-byte blocks. -/
def pad (m : List (BitVec 8)) : List (BitVec 8) :=
  m ++ [0x80#8] ++ List.replicate ((119 - m.length % 64) % 64) 0#8 ++
    (List.range 8).map fun i => BitVec.ofNat 8 ((8 * m.length) >>> (8 * (7 - i)))

def words : List (BitVec 8) → List W
  | a :: b :: c :: d :: rest => (a ++ b ++ c ++ d : BitVec 32) :: words rest
  | _ => []

/-- The last sixteen words of the schedule, newest first, become the next one. -/
def next (w : List W) : W :=
  let x := w.getD 1 0
  let y := w.getD 14 0
  (x.rotateRight 17 ^^^ x.rotateRight 19 ^^^ x >>> 10) + w.getD 6 0 +
    (y.rotateRight 7 ^^^ y.rotateRight 18 ^^^ y >>> 3) + w.getD 15 0

def schedule : Nat → List W → List W
  | 0, w => w.reverse
  | n + 1, w => schedule n (next w :: w)

def round : List W → W × W → List W
  | [a, b, c, d, e, f, g, h], (k, w) =>
    let t := h + (e.rotateRight 6 ^^^ e.rotateRight 11 ^^^ e.rotateRight 25) +
      ((e &&& f) ^^^ (~~~e &&& g)) + k + w
    let u := (a.rotateRight 2 ^^^ a.rotateRight 13 ^^^ a.rotateRight 22) +
      ((a &&& b) ^^^ (a &&& c) ^^^ (b &&& c))
    [t + u, a, b, c, d + t, e, f, g]
  | s, _ => s

def block (s w : List W) : List W :=
  List.zipWith (· + ·) s ((k.zip (schedule 48 w.reverse)).foldl round s)

def blocks : Nat → List W → List W → List W
  | 0, s, _ => s
  | n + 1, s, w => blocks n (block s (w.take 16)) (w.drop 16)

def hex (w : W) : List Char :=
  (List.range 8).map fun i => (w.toNat >>> (4 * (7 - i)) % 16).digitChar

def digits (m : List (BitVec 8)) : List Char :=
  let w := words (pad m)
  (blocks (w.length / 16) initial w).flatMap hex

def digest (m : List (BitVec 8)) : String := String.ofList (digits m)

end HirselMachine.Sha256
