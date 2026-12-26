import CheckedIR.Decode

namespace CheckedIR.EvidenceContractTests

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
  let abi = raw.replace "\"abi\":\"hirsel-x86-64-v1\"" "\"abi\":\"hirsel-x86-64-v2\""
  let target = raw.replace "\"target\":\"x86_64-unknown-linux-gnu\"" "\"target\":\"aarch64-unknown-linux-gnu\""
  let version = raw.replace "hirsel.evidence.v2" "hirsel.evidence.v3"
  let op = raw.replace "\"op\":\"add\"" "\"op\":\"future\""
  let inst = raw.replace "\"kind\":\"binary\"" "\"kind\":\"unsupported\""
  let truncated := raw.take (raw.length - 1)
  for (label, mutation) in [
    ("wrong ABI", abi), ("mismatched target", target), ("unknown version", version),
    ("unknown op", op), ("unsupported instruction", inst), ("truncated JSON", truncated)
  ] do
    expectInvalid label mutation

end CheckedIR.EvidenceContractTests
