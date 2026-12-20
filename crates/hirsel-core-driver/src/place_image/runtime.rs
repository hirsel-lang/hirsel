//! Runtime-release helpers for service inspection without compiling a standalone ELF.
use super::*;
pub(super) fn launch_plan(
    recipe: &Recipe,
    annex: &Annex,
    options: &NativeOptions,
) -> Result<hirsel_core_net::LaunchPlan, NativeStop> {
    let main = recipe.serve().expect("admitted Serve");
    let entry = match &main.role {
        Role::Serve(wire::Serve::Place(placement)) => &placement.factory.identity,
        _ => &main.identity,
    };
    let parameters = annex
        .1
        .as_deref()
        .ok_or_else(|| NativeStop::Entry("Serve lacks startup parameters".into()))?;
    let (options, _) = launch_options(recipe, parameters, None, options)?;
    crate::native_entry::launch_plan(&entry.definition.to_string(), parameters, &options)
}
