//! The canonical identity of a packed Place module build.
//!
//! Every `NativeOptions` field is classified here. A field is either encoded
//! (it can change the module's bytes), fixed by the recipe root (the release's
//! launch options overwrite it before assembly), or irrelevant to a module. The
//! destructure is exhaustive, so a new option does not compile until it is
//! classified.
use super::*;

const TOOLCHAIN: &str = "hirsel.packed-assembly-toolchain.v2";
const IDENTITY: &str = "hirsel.packed-build-identity.v1";

pub fn packed_build_key(
    root: ContentHash,
    toolchain: ContentHash,
) -> Result<ContentHash, NativeStop> {
    Ok(key(IDENTITY, &(root, toolchain))?)
}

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

pub(super) fn packed_toolchain(
    recipe: &Recipe,
    parameters: &[EntryParameter],
    options: &NativeOptions,
) -> Result<ContentHash, NativeStop> {
    let (options, _) = module_options(recipe, parameters, options)?;
    let library = installed_std_identity(options.compiler);
    code_inputs(&options, library)
}

pub(super) fn code_inputs(
    options: &NativeOptions,
    library: Option<ContentHash>,
) -> Result<ContentHash, NativeStop> {
    let NativeOptions {
        compiler: _,
        recording: _,
        store_teardown: _,
        profiling: _,
        capture: _,
        coverage: _,
        backend: _,
        codegen: _,
        target: _,
        output_kind: _,
        logical_charge_report: _,
        test_sweep: _,
        sim_providers: _,
        debug_lines,
        place_allowance,
        stack_reserve,
        registered_runtime_digest,
        // Compiler is process-only. Only Dedicated assembly links its pin.
        source_worker: _,
        platform,
        exec_grants,
        // Fixed by the recipe root: the release's launch options replace them.
        grant_mask: _,
        directories: _,
        net_rules: _,
        unix_roots: _,
        hub_entries: _,
        child_calls: _,
        delegated_places: _,
        secret_grants: _,
        cred_grants: _,
        foreign_grants: _,
        loader_pools: _,
        env_patterns: _,
        root_limit: _,
        accepts_place_links: _,
        default_place_root: _,
        // Irrelevant to a module's bytes.
        output: _,
        cas: _,
        place_publications: _,
        keep_image: _,
        remote: _,
        verdict_epochs: _,
        observed: _,
        workers: _,
        require_entry_grants: _,
        standalone: _,
        module_exports: _,
        sizing: _,
        instance_limit: _,
        law_timing: _,
        manifest_test_grants: _,
        replay: _,
        entry_providers: _,
        sim_config: _,
        cores: _,
        link: _,
        runtime: _,
        // A module links no runtime archive, so neither the contained twin
        // nor a selection reaches its bytes.
        contained_runtime: _,
        engine: _,
    } = options;
    let environment =
        ContentHash::of_bytes(&crate::native::environment(options, hirsel_mod::abi())?);
    let bases: Vec<_> = exec_grants.iter().map(|grant| &grant.base).collect();
    Ok(key(
        TOOLCHAIN,
        &(
            environment,
            debug_lines,
            place_allowance,
            stack_reserve,
            registered_runtime_digest,
            platform.as_ref().map(|pack| pack.root),
            library,
            bases,
        ),
    )?)
}

pub(super) fn installed_std_identity(
    compiler: hirsel_core_ids::CompilerIdentity,
) -> Option<ContentHash> {
    let executable = hirsel_host_tools::compiler_executable().ok()?;
    let installed = crate::installation::Installed::discover(&executable).ok()??;
    installed
        .product(compiler, "std")
        .ok()?
        .map(|image| image.identity)
}

#[cfg(test)]
#[path = "build_identity_laws.rs"]
mod laws;
