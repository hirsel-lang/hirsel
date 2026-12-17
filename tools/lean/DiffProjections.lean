import Generated.OMap
import RegisterProofs

open std.omap

private def leaf (stamp : UInt64) (count firstKey : Nat) : Node UInt64 UInt64 :=
  .mk stamp 0 (UInt64.ofNat count) ⟨0, 0⟩
    ((List.range' firstKey count).map fun k => ⟨UInt64.ofNat k, UInt64.ofNat k⟩) [] none

private def row (version : OMap UInt64 UInt64) : String :=
  let count := toString (len version)
  match root version with
  | none => count
  | some n => s!"{count} {node_id n} {node_level n} {node_count n} {node_len n}"

private def omapRows : List String :=
  row (snapshot new) :: (List.range 32).flatMap fun i =>
    let left := leaf 10 (i + 1) 0
    let right := leaf 20 (32 - i) 32
    let branch := Node.mk 30 1 33 ⟨0, 0⟩ [] [left, right] (some [.Decoded 32])
    [row (snapshot (from_root (some branch))), row (snapshot (from_root (some left)))]

private def registerRows : IO Unit := do
  for size in [112, 120, 257] do
    let candidate := (List.range size).map UInt8.ofNat
    let saved := Vector.ofFn (n := 48) fun i =>
      UInt8.ofNat (i.val + if i.val < 8 then 9 else if i.val < 16 then 41 else 65)
    let frame := Vector.ofFn (n := 65) fun i => UInt8.ofNat (size + i.val + 1)
    for origin in [none, some frame] do
      let report := fun observed => do
        match store.history.history_claim_same candidate saved origin observed with
        | .ok reply => IO.println reply
        | .error e => throw <| IO.userError s!"register length {size} raised {repr e}"
      let expected := RegisterProofs.expected candidate saved origin
      if origin.isSome then report (expected.take size)
      report expected
      for i in [:expected.length] do
        report (expected.modify i (· ^^^ 1))
      report expected.dropLast

def main (args : List String) : IO Unit := do
  match args with
  | ["omap"] => for line in omapRows do IO.println line
  | ["register"] => registerRows
  | _ => throw <| IO.userError "expected omap or register"
