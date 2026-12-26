import HirselMachine.Placed

namespace HirselMachine

private def workerEntry : List Nat := "_start".toList.map Char.toNat
private def workerTarget : List Nat := "worker_launch".toList.map Char.toNat
private def workerCode : List Nat :=
  [80, 72, 199, 4, 36, 2, 0, 0, 0, 72, 137, 224, 72, 139, 60, 36,
    232, 27, 0, 0, 0, 72, 137, 4, 36, 72, 137, 224, 15, 31, 64, 0,
    243, 144, 235, 252]

private def check (condition : Bool) (message : String) : IO Unit :=
  if condition then pure () else throw (IO.userError message)

def main : IO Unit := do
  let bytes ← IO.FS.readBinFile "../../core/hosts/prof_image/testdata/worker.elf"
  let raw := bytes.toList.toArray.map fun byte => byte.toNat
  let some placed := extractPlaced raw workerEntry workerTarget 0x2012a0 16
    | throw (IO.userError "the tracked worker ELF did not decode")
  check (decide (placed.fileOffset = 0x270)) "wrong .text file offset"
  check (decide (placed.entryOffset = 0)) "wrong entry offset"
  check (decide (placed.callTarget = 0x2012a0)) "wrong independently computed call target"
  check (decide (placed.code = workerCode)) "wrong placed entry bytes"
  check (checkPlaced raw workerEntry workerTarget workerCode 0x2012a0 16 0x270)
    "the exact placement check refused the real image"
  let changed := raw.set! 624 0
  check (!checkPlaced changed workerEntry workerTarget workerCode 0x2012a0 16 0x270)
    "a changed placed byte was accepted"
  let shifted := raw.set! 641 28
  check (decide (extractPlaced shifted workerEntry workerTarget 0x2012a0 16 = none))
    "a shifted rel32 target was accepted"
  let malformed := raw.set! 4 1
  check (decide (extractPlaced malformed workerEntry workerTarget 0x2012a0 16 = none))
    "a non-ELF32 image was accepted"
  let truncated := raw.extract 0 768
  check (decide (extractPlaced truncated workerEntry workerTarget 0x2012a0 16 = none))
    "a truncated image was accepted"
  let outOfRange := raw.set! 2761 255
  check (decide (extractPlaced outOfRange workerEntry workerTarget 0x2012a0 16 = none))
    "an out-of-range section was accepted"
  IO.println "real placed ELF extraction and negative controls passed"

#eval main

end HirselMachine
