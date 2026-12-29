import Places.Bindings
import Places.RecipeFixtures
import Places.RelayPolicy
import Lean.Elab.Command

/-! The build fails when a theorem here rests on more than Lean's own three axioms. -/

open Lean Elab Command in
run_cmd do
  let allowed := #[`propext, `Classical.choice, `Quot.sound]
  let env ← getEnv
  for name in [`Places.Recipe.walk_exact, `Places.Recipe.Input.accepted_exact,
      `Places.Recipe.Input.sharing_preserves_all, `Places.Recipe.Input.accepted_slots,
      `Places.Recipe.distinct_assemblies,
      `Places.installation_owns_namespace, `Places.other_app_refused,
      `Places.current_approval, `Places.only_named_rights, `Places.dropped_holder_is_denied,
      `Places.replacement_keeps_charges, `Places.replacement_replays_for_new_holder,
      `Places.charges_fit_current_limits, `Places.Control.withdrawn_binding_is_refused,
      `Places.Control.retained_binding_is_confirmed_again,
      `Places.RelayPolicy.asciiLower_idem, `Places.RelayPolicy.stripSensitive_idem,
      `Places.RelayPolicy.relayRequest_strips_sensitive,
      `Places.RelayPolicy.relayRequest_preserves_safe,
      `Places.RelayPolicy.relayResponse_strips_origin_state,
      `Places.RelayPolicy.relay_compose_boundary,
      `Places.RelayPolicy.request_predicate_leaks_set_cookie,
      `Places.RelayPolicy.response_predicate_leaks_cookie,
      `Places.RelayPolicy.case_sensitive_strip_leaks_mixed_case,
      `Places.RelayPolicy.unvalidated_post_strip_addition_leaks] do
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
