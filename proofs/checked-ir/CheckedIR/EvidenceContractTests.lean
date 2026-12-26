import CheckedIR.Decode
import Lean

namespace CheckedIR.EvidenceContractTests

open Lean Elab Command

private def expectInvalid (label : String) (raw : String) : IO Unit := do
  match Decode.decodeEvidence raw with
  | .error _ => pure ()
  | .ok _ => throw <| IO.Error.userError s!"accepted evidence contract mutation {label}"

elab "check_evidence_contract " path:str : command => do
  let file := (System.FilePath.parent (← getFileName)).getD "." / path.getString
  let raw ← IO.FS.readFile file
  match Decode.decodeEvidence raw with
  | .error e => throwError "canonical evidence was rejected: {e}"
  | .ok _ => pure ()
  let dir := file.parent.getD "."
  for (label, name) in [
    ("unknown op", "unknown-op.json"), ("wrong ABI", "wrong-abi.json"),
    ("mismatched target", "mismatched-target.json"), ("unknown version", "unknown-version.json"),
    ("unsupported instruction", "unsupported-instruction.json"), ("truncated JSON", "truncated-json.json")
  ] do
    let mutation ← IO.FS.readFile (dir / name)
    expectInvalid label mutation

end CheckedIR.EvidenceContractTests
