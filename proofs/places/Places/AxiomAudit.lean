import Places.Bindings
import Places.RecipeFixtures
import Lean.Elab.Command

/-! The build fails when a theorem here rests on more than Lean's own three axioms. -/

open Lean Elab Command in
run_cmd do
  let allowed := #[`propext, `Classical.choice, `Quot.sound]
  let env ← getEnv
  for name in [`Places.Recipe.walk_exact, `Places.Recipe.Input.accepted_exact,
      `Places.Recipe.Input.sharing_preserves_all, `Places.Recipe.Input.accepted_slots,
      `Places.Recipe.distinct_assemblies] do
    unless (env.find? name).any (·.isTheorem) do throwError "missing theorem {name}"
  let mut theorems : Nat := 0
  for (name, info) in env.constants.toList do
    let some module := env.getModuleIdxFor? name | continue
    unless (env.header.moduleNames[module]!).getRoot == `Places do continue
    if let .thmInfo _ := info then
      theorems := theorems + 1
      for used in ← liftCoreM (collectAxioms name) do
        unless allowed.contains used do throwError "{name} depends on {used}"
  if theorems == 0 then throwError "the axiom audit found no theorem"
  logInfo m!"axiom audit: {theorems} theorems"
