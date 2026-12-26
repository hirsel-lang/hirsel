import HirselMachine.Placed
import HirselMachine.Sha256

/-! Runs `checkPlaced` on an executable that Hirsel built and on damaged copies of it:
`lake env lean --run PlacedConsumer.lean IMAGE EVIDENCE SELECTOR`. -/

open CheckedIR HirselMachine

def check (condition : Bool) (message : String) : IO Unit :=
  if condition then pure () else throw (IO.userError message)

def word (raw : Array Nat) (offset width : Nat) : Nat :=
  (List.range width).foldr (fun i high => raw[offset + i]! + 256 * high) 0

def patch (raw : Array Nat) (offset width value : Nat) : Array Nat :=
  (List.range width).foldl (fun out i => out.set! (offset + i) (value / 256 ^ i % 256)) raw

def main (args : List String) : IO Unit := do
  let [imagePath, evidencePath, selector] := args
    | throw (IO.userError "usage: PlacedConsumer IMAGE EVIDENCE SELECTOR")
  let raw := (← IO.FS.readBinFile imagePath).data.map (·.toNat)
  let bundle ← IO.ofExcept (Decode.decodeEvidence (← IO.FS.readFile evidencePath))
  let ev ← IO.ofExcept (Decode.findDefinition bundle selector)
  let size := ev.member.codeBytes
  let codeAt := bundle.build.textOffset + bundle.build.prefixBytes + ev.member.linkOffset
  let code := (raw.extract codeAt (codeAt + size)).toList
  check (Sha256.digest (code.map (BitVec.ofNat 8)) == ev.member.codeSha256)
    "the image does not hold the code that the evidence names"

  -- The segments, read here without the checker.
  let table := word raw 32 8
  let count := word raw 56 2
  let loads := (List.range count).map (table + 56 * ·) |>.filter (word raw · 4 == 1)
  let holds (at_ : Nat) : Bool :=
    word raw (at_ + 8) 8 ≤ codeAt && codeAt + size ≤ word raw (at_ + 8) 8 + word raw (at_ + 32) 8
  let [segment] := loads.filter holds | throw (IO.userError "expected one segment with the code")
  let some other := loads.find? (!holds ·) | throw (IO.userError "expected a second segment")
  let fileAt := word raw (segment + 8) 8
  let entry := word raw (segment + 16) 8 + (codeAt - fileAt)
  let some callAt := (List.range bundle.build.textBytes).map (bundle.build.textOffset + ·) |>.find?
      fun i => raw[i]! == 0xe8 &&
        (i + 5 + word raw (i + 1) 4) % 2 ^ 32 == codeAt
    | throw (IO.userError "no call reaches the code")
  let call := entry + callAt - codeAt
  let accepts (image : Array Nat) : Bool := checkPlaced image bundle selector call code
  let refuses (image : Array Nat) (what : String) : IO Unit :=
    check (!accepts image) s!"accepted {what}"

  let some placed := extractPlaced raw bundle selector call
    | throw (IO.userError "the image was refused")
  check (accepts raw && placed.fileOffset == codeAt && placed.entryAddress == entry)
    "wrong placement"

  refuses (patch raw codeAt 1 (raw[codeAt]! ^^^ 1)) "a changed code byte"
  refuses (patch raw (callAt + 1) 1 (raw[callAt + 1]! ^^^ 1)) "a call to another address"
  refuses (patch raw 4 1 1) "a 32-bit image"

  refuses (patch raw (segment + 4) 4 4) "a segment without X"
  refuses (patch raw (segment + 4) 4 1) "a segment without R"
  refuses (patch raw (segment + 4) 4 7) "a writable segment"
  refuses (patch raw (segment + 16) 8 (word raw (segment + 16) 8 + 4096))
    "a segment at another address"

  -- The file range may end with the code, and not one byte earlier.
  let exactly := codeAt + size - fileAt
  check (accepts (patch raw (segment + 32) 8 exactly)) "refused a segment that ends with the code"
  refuses (patch raw (segment + 32) 8 (exactly - 1)) "code beyond p_filesz"
  refuses (patch raw (segment + 40) 8 (exactly - 1)) "a p_memsz below p_filesz"

  -- One page of zeros from another segment, on each side of the pages that hold the code.
  let zeros (address : Nat) : Array Nat :=
    patch (patch (patch (patch raw (other + 8) 8 0) (other + 16) 8 address) (other + 32) 8 0)
      (other + 40) 8 1
  let first := entry / 4096 * 4096
  let last := (entry + size - 1) / 4096 * 4096
  check (accepts (zeros (first - 4096)) && accepts (zeros (last + 4096)))
    "refused a segment on a neighbouring page"
  refuses (zeros first) "another segment over the first page of the code"
  refuses (zeros last) "another segment over the last page of the code"
  let twin := (List.range 48).foldl (fun out i => out.set! (other + 8 + i) raw[segment + 8 + i]!) raw
  refuses (patch twin (other + 16) 8 (word raw (segment + 16) 8 + 2 ^ 30))
    "a second segment with the code's file range"

  refuses (raw.extract 0 (table + 56 * count - 1)) "a truncated header table"
  refuses (patch raw 32 8 (raw.size - 56 * count + 1)) "a header table that ends past the image"
  refuses (patch raw 54 2 64) "another header size"
  refuses (patch raw 56 2 0) "an empty header table"
  refuses (patch raw 56 2 0xffff) "a header count kept elsewhere"
  IO.println s!"{selector}: {size} bytes at {entry}, mapped to read and execute"
