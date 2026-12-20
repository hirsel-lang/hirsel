import Lean.Elab.Command

/-!
`audit_axioms` fails the build when any theorem outside `Init`, `Std`, `Lean` and `Lake`
depends on an axiom other than `propext`, `Classical.choice` and `Quot.sound`.
-/

namespace CheckedIR

open Lean Elab Command in
elab "audit_axioms" : command => do
  let allowed := #[`propext, `Classical.choice, `Quot.sound]
  let env ← getEnv
  let mut seen : Array Name := #[]
  let mut theorems : Nat := 0
  for (name, info) in env.constants.toList do
    let some module := env.getModuleIdxFor? name | continue
    if [`Init, `Std, `Lean, `Lake].contains (env.header.moduleNames[module]!).getRoot then continue
    if let .thmInfo _ := info then
      theorems := theorems + 1
      for axiomName in ← liftCoreM (collectAxioms name) do
        unless allowed.contains axiomName do
          throwError "{name} depends on unexpected axiom {axiomName}"
        unless seen.contains axiomName do
          seen := seen.push axiomName
  if theorems == 0 then
    throwError "the axiom audit found no theorem"
  logInfo m!"axiom audit: {theorems} theorems depend on axioms: {seen.qsort Name.lt}"

end CheckedIR
