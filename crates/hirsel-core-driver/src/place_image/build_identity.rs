//! Module options selected by a packed Place release.
use super::*;

/// The module options a release selects under `options`: its launch
/// options, Module output and, under LLVM, the Speed profile.
pub(super) fn module_options(
    recipe: &Recipe,
    parameters: &[EntryParameter],
    options: &NativeOptions,
) -> Result<(NativeOptions, EntryDecl), NativeStop> {
    let (mut options, decl) = launch_options(recipe, parameters, None, options)?;
    options.output_kind = OutputKind::Module;
    if options.backend == Backend::Llvm {
        options.codegen = hirsel_core_ids::CodegenProfile::Speed;
    }
    Ok((options, decl))
}
