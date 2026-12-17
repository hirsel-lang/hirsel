open Lean in
run_cmd do
  let allowed := #[`propext, `Classical.choice, `Quot.sound]
  let env ← getEnv
  let mut count : Nat := 0
  for (name, info) in env.constants.map₂.toList do
    if let .thmInfo _ := info then
      count := count + 1
      for axiomName in ← collectAxioms name do
        unless allowed.contains axiomName do
          throwError "{name} depends on unexpected axiom {axiomName}"
  if count == 0 then throwError "empty theorem audit"
  logInfo m!"Audited {count} local theorems"
  for name in requiredTheorems do
    let some (.thmInfo _) := env.find? name | throwError "missing theorem {name}"
    logInfo m!"Checked {name}"
