//! Shared Dedicated executable assembly setup and cache-key derivation so
//! `assemble_over` and launcher cache lookups compute identical identities.
use super::*;

pub(super) enum Entries<'a> {
    Serve,
    PackedInstall,
    Tests(&'a [TestRoot]),
}

impl Entries<'_> {
    pub(super) fn binding(
        &self,
        serve: &Export,
        fingerprint: ContentHash,
    ) -> Result<(ContentHash, ContentHash), NativeStop> {
        if !matches!(self, Self::PackedInstall) {
            return Ok((serve.address, fingerprint));
        }
        let Role::Serve(wire::Serve::Place(placement)) = &serve.role else {
            return Err(NativeStop::Entry("packed install requires a Place".into()));
        };
        // Separate both early and final link lookups from a dedicated
        // executable of the same recipe, which binds Serve's revision.
        let address = placement.factory.address;
        let fingerprint = key("hirsel.packed-install.v1", &(fingerprint, address))?;
        Ok((address, fingerprint))
    }
}

impl Publication {
    /// The standalone installer enters Serve, but the Place that will open
    /// its activation serves the factory from this very same recipe.
    pub fn assemble_packed_install(
        self,
        mut options: NativeOptions,
        library: Option<&Path>,
    ) -> Result<BuildProduct, NativeStop> {
        options.place_allowance = Some(self.recipe.launch.n_place);
        options.accepts_place_links = self.recipe.launch.accepts_place_links;
        crate::working_sets::finish_materialisation();
        let std = self.std_side(&options, library)?;
        self.assemble_entries(
            &options,
            Default::default(),
            std,
            library,
            Entries::PackedInstall,
        )
    }
}

pub(super) struct DedicatedSetup {
    pub(super) options: NativeOptions,
    pub(super) target: hirsel_core_layout::Target,
    pub(super) tools: crate::tool_inputs::Toolchain,
    pub(super) link: crate::tool_inputs::LinkRecipe,
    pub(super) optimised: bool,
    pub(super) emitter: ContentHash,
    pub(super) image: ContentHash,
    pub(super) codegen: ContentHash,
    pub(super) fingerprint: ContentHash,
    pub(super) link_closure: ContentHash,
}

pub(super) fn dedicated_setup(
    recipe: &Recipe,
    link_archives: &LinkArchives,
    is_place: bool,
    mut options: NativeOptions,
    std: Option<&StdSide>,
) -> Result<DedicatedSetup, NativeStop> {
    let target = hirsel_core_layout::Target::from_triple(&options.target)
        .filter(|_| options.backend.supports_target(&options.target))
        .ok_or_else(|| {
            NativeStop::Entry(format!("unsupported recipe target {}", options.target))
        })?;
    // A dedicated Place carries the whole serving closure in its executable.
    // Select the compact profile before deriving both the object keys and
    // the assembly fingerprint, including for the launcher's early lookup.
    if is_place
        && options.output_kind == OutputKind::Executable
        && options.backend == Backend::Cranelift
        && !options.codegen.optimized()
    {
        options.codegen = hirsel_core_ids::CodegenProfile::Size;
    }
    let (tools, link) = match &options.observed {
        Some(observed) => observed.as_ref().clone(),
        None => crate::tool_inputs::native_toolchain(&options)?,
    };
    // The recipe's checked reach selects the one runtime archive it links;
    // its native closure names that archive.
    let engine = crate::native_entry::reached_engine(&recipe.foreign_modules);
    let options = options.select_for_link(engine)?.into_owned();
    let linked = tools.linked_runtime(engine)?;
    let system = link_archives.system_libraries();
    if is_place && options.output_kind == OutputKind::Executable {
        crate::tool_inputs::system::require_place(&options.target, &system)?;
        link_archives.require_place_p3(options.compiler, &link, linked)?;
    }
    let link = link_archives
        .link_recipe(options.compiler, &link, linked, options.output_kind)
        .with_system(&system)?;
    let optimised = options.llvm_release();
    if optimised != std.is_some() {
        return Err(NativeStop::Entry(
            "an optimised LLVM build, and only one, assembles over a release std".into(),
        ));
    }
    // Native bodies and lent std code can operate on the same live Map.
    let emitter = emitter(&options, tools.runtime, &target)?;
    use std::os::unix::ffi::OsStrExt;
    let image = archive::toolchain_image(&options, tools.image)?;
    let image = match options.source_pin().map_err(NativeStop::Entry)? {
        Some(pin) => key("hirsel.dedicated-source-worker.v1", &(image, pin))?,
        None => image,
    };
    let image = match options.guest_pin().map_err(NativeStop::Entry)? {
        Some(pin) => key("hirsel.dedicated-guest-worker.v1", &(image, pin))?,
        None => image,
    };
    let codegen = key(
        "hirsel.release-codegen.v2",
        &(
            std.map(|std| std.key),
            std.and_then(StdSide::lent_key),
            (emitter, optimised.then_some(options.instance_limit)),
            tools.environment,
            options.output_kind,
        ),
    )?;
    let fingerprint = key(
        "hirsel.assembly-environment.v5",
        &(
            codegen,
            image,
            tools.runtime,
            linked,
            link.identity,
            options.debug_lines,
            options.recording,
            options.place_allowance,
            options.stack_reserve,
            options
                .exec_grants
                .iter()
                .map(|grant| grant.base.encode())
                .collect::<Vec<_>>(),
            &options.replay,
            options
                .logical_charge_report
                .as_ref()
                .map(|path| path.as_os_str().as_bytes()),
        ),
    )?;
    let link_closure = crate::foreign_archive::late_load::link_closure(link.identity, linked);
    Ok(DedicatedSetup {
        options,
        target,
        tools,
        link,
        optimised,
        emitter,
        image,
        codegen,
        fingerprint,
        link_closure,
    })
}

impl crate::code_admission::RuntimeRelease {
    /// For dedicated builds without release std, compute `(toolchain, link_closure)`
    /// directly from the admitted closure without reading any bodies. Returns `Ok(None)`
    /// for optimised LLVM builds, which resolve `std_side` in `assemble_image_or_cached`.
    pub fn dedicated_assembly_key(
        &self,
        options: &NativeOptions,
    ) -> Result<Option<(ContentHash, ContentHash)>, NativeStop> {
        let main = self.recipe().serve().expect("admitted Serve");
        let annex = &self.closure.export.units[&main.identity].annex;
        let parameters = annex
            .1
            .as_deref()
            .ok_or_else(|| NativeStop::Entry("Serve lacks startup parameters".into()))?;
        let (launched, _) = launch_options(self.recipe(), parameters, None, options)?;
        if launched.llvm_release() {
            return Ok(None);
        }
        let is_place = crate::native_entry::reaches_place(
            self.closure
                .export
                .addresses
                .keys()
                .map(|identity| &identity.definition),
            |package| self.recipe().toolchain.contains(package),
        );
        let setup = dedicated_setup(self.recipe(), &self.link_archives, is_place, launched, None)?;
        Ok(Some((setup.fingerprint, setup.link_closure)))
    }
}
