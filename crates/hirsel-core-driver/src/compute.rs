//! Admission and compilation of closed compute exports.
use crate::prelude::*;
use crate::reachability::authority;
use crate::{CheckProduct, CheckRequest, ContentHash, DefPath, Driver, Meter};
use hirsel_core_front::{DeclBody, Kind, Mode, Program, Repr, TyId, TyKind, TyRead};
use hirsel_core_ids::PackageId;
use hirsel_core_ir::{Identity, release_recipe::GrantBinding};
use hirsel_core_layout::BuildTarget;
use std::collections::{BTreeMap, BTreeSet};
use std::io;

mod calls;
use crate::codec_schema as schema;
mod walk;

pub use hirsel_compute::{
    ComputeDescriptor, ComputeExport, ComputeIndirect, ComputeKit, ComputeProfile, EngineDepth,
    ModuleBuild, ModuleLink, ObjectCache, Observe, RetainedSymbol, Role, has_f,
};
use hirsel_compute::{Units, operations};

const LINK_TOOLS: hirsel_compute::LinkTools = hirsel_compute::LinkTools {
    linker: crate::tool_inputs::INSTALLED_LINKER,
    command: |path| crate::tool_inputs::tool_command(path),
    failure: |path, output| {
        crate::tool_inputs::tool_failure(path.display(), path.as_os_str(), output)
    },
    llvm_library: crate::tool_inputs::llvm_library,
};

/// Build with the driver's current job and memory budget.
pub fn module_build(compiler: ContentHash) -> ModuleBuild<'static> {
    ModuleBuild::new(
        compiler,
        crate::native::release::compute_partition_workers(),
    )
}

/// Link a closed module behind the word boundary, using the driver's tools.
pub fn link_module(
    module: &hirsel_core_ir::Module,
    exports: &[Identity],
    kit: &ComputeKit,
    profile: ComputeProfile,
    build: &ModuleBuild<'_>,
) -> io::Result<ModuleLink> {
    hirsel_compute::link_module(module, exports, kit, profile, build, &LINK_TOOLS)
}

pub(super) struct Selection<'a> {
    roots: &'a [DefPath],
    package: &'a PackageId,
    descriptor: Option<(ComputeDescriptor, bool)>,
    target: BuildTarget,
    allow_packet_grants: bool,
    units: Option<&'a mut Units>,
    adapters: Option<&'a BTreeMap<DefPath, Identity>>,
    state: Option<&'a DefPath>,
}

impl crate::checked::ProductProof for Selection<'_> {
    fn prove(
        &mut self,
        program: &Program<'_>,
        product: &CheckProduct,
        tests: &BTreeSet<hirsel_core_resolve::SourceId>,
    ) -> io::Result<()> {
        self.check(program, product, tests)
    }
}

pub trait ComputeDriver {
    /// Prove the selected product against current checked bodies, including on a cache hit.
    fn check_compute(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        grants: &[GrantBinding],
        cached: Option<&ComputeDescriptor>,
        meter: &mut Meter,
    ) -> io::Result<ComputeDescriptor>;

    /// The words boundary for in-process qualification of a freestanding
    /// product: each entry takes its argument words as its wire input and
    /// returns its result words. The public build and SDK target tables are
    /// independent of this entry.
    fn compile_compute(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        kit: &ComputeKit,
        profile: ComputeProfile,
        meter: &mut Meter,
    ) -> io::Result<(ComputeDescriptor, Vec<u8>)>;

    /// The closed module a words-boundary compute build of `roots` lowers,
    /// before any engine sees it. For the gate harnesses only.
    fn compute_module(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        profile: ComputeProfile,
        meter: &mut Meter,
    ) -> io::Result<(ComputeDescriptor, hirsel_core_ir::Module)>;

    /// Link the checked entry set behind the compute ABI v2 call boundary.
    /// `state` names the type an open leaves in the instance.
    fn compile_compute_abi(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        kit: &ComputeKit,
        profile: ComputeProfile,
        goal: hirsel_core_ids::CodegenProfile,
        input_bytes: u32,
        meter: &mut Meter,
    ) -> io::Result<(ComputeDescriptor, Vec<u8>)>;

    /// Link the framed product and record the symbols retained by the final linker.
    fn measure_compute_abi(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        kit: &ComputeKit,
        profile: ComputeProfile,
        goal: hirsel_core_ids::CodegenProfile,
        input_bytes: u32,
        meter: &mut Meter,
    ) -> io::Result<(Vec<u8>, Vec<RetainedSymbol>)>;

    /// Build the same framed exports for the native executable runner, returning
    /// its linked source map for cause-site comparison.
    fn compile_compute_native(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        exports: &[ComputeExport],
        state: Option<&DefPath>,
        options: &crate::native::NativeOptions,
        meter: &mut Meter,
    ) -> Result<(crate::BuildProduct, hirsel_core_ir::source::SourceMap), crate::NativeStop>;
}

pub(crate) trait ComputeSteps {
    fn compute_frames(
        &mut self,
        request: &mut CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        grants: &[GrantBinding],
        meter: &mut Meter,
    ) -> io::Result<BTreeMap<DefPath, Identity>>;

    fn compile_compute_boundary(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        kit: &ComputeKit,
        profile: ComputeProfile,
        goal: hirsel_core_ids::CodegenProfile,
        input_bytes: Option<u32>,
        symbols: Option<&mut Vec<RetainedSymbol>>,
        meter: &mut Meter,
    ) -> io::Result<(ComputeDescriptor, Vec<u8>)>;

    fn compute_selection(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        grants: &[GrantBinding],
        cached: Option<&ComputeDescriptor>,
        meter: &mut Meter,
        target: BuildTarget,
        allow_packet_grants: bool,
        units: Option<&mut Units>,
        adapters: Option<&BTreeMap<DefPath, Identity>>,
    ) -> io::Result<(ComputeDescriptor, bool)>;
}

impl ComputeDriver for Driver {
    fn check_compute(
        &mut self,
        mut request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        grants: &[GrantBinding],
        cached: Option<&ComputeDescriptor>,
        meter: &mut Meter,
    ) -> io::Result<ComputeDescriptor> {
        let adapters = self.compute_frames(&mut request, package, roots, state, grants, meter)?;
        self.compute_selection(
            request,
            package,
            roots,
            state,
            grants,
            cached,
            meter,
            BuildTarget::Wasm32,
            true,
            None,
            Some(&adapters),
        )
        .map(|(descriptor, _)| descriptor)
    }

    fn compile_compute(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        kit: &ComputeKit,
        profile: ComputeProfile,
        meter: &mut Meter,
    ) -> io::Result<(ComputeDescriptor, Vec<u8>)> {
        self.compile_compute_boundary(
            request,
            package,
            roots,
            None,
            kit,
            profile,
            hirsel_core_ids::CodegenProfile::Speed,
            None,
            None,
            meter,
        )
    }

    #[doc(hidden)]
    fn compute_module(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        profile: ComputeProfile,
        meter: &mut Meter,
    ) -> io::Result<(ComputeDescriptor, hirsel_core_ir::Module)> {
        profile.admit(None)?;
        let mut units = Units::default();
        let (descriptor, _) = self.compute_selection(
            request,
            package,
            roots,
            None,
            &[],
            None,
            meter,
            BuildTarget::Wasm32,
            false,
            Some(&mut units),
            Some(&BTreeMap::new()),
        )?;
        let exports: Vec<_> = descriptor
            .exports
            .iter()
            .map(|e| Identity::plain(e.definition.clone()))
            .collect();
        let module = units.join(&exports)?;
        Ok((descriptor, module))
    }

    #[allow(clippy::too_many_arguments)]
    fn compile_compute_abi(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        kit: &ComputeKit,
        profile: ComputeProfile,
        goal: hirsel_core_ids::CodegenProfile,
        input_bytes: u32,
        meter: &mut Meter,
    ) -> io::Result<(ComputeDescriptor, Vec<u8>)> {
        self.compile_compute_boundary(
            request,
            package,
            roots,
            state,
            kit,
            profile,
            goal,
            Some(input_bytes),
            None,
            meter,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn measure_compute_abi(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        kit: &ComputeKit,
        profile: ComputeProfile,
        goal: hirsel_core_ids::CodegenProfile,
        input_bytes: u32,
        meter: &mut Meter,
    ) -> io::Result<(Vec<u8>, Vec<RetainedSymbol>)> {
        let mut symbols = Vec::new();
        let (_, wasm) = self.compile_compute_boundary(
            request,
            package,
            roots,
            state,
            kit,
            profile,
            goal,
            Some(input_bytes),
            Some(&mut symbols),
            meter,
        )?;
        Ok((wasm, symbols))
    }

    fn compile_compute_native(
        &mut self,
        mut request: CheckRequest,
        package: &PackageId,
        exports: &[ComputeExport],
        state: Option<&DefPath>,
        options: &crate::native::NativeOptions,
        meter: &mut Meter,
    ) -> Result<(crate::BuildProduct, hirsel_core_ir::source::SourceMap), crate::NativeStop> {
        if exports.iter().any(|export| export.packet_grants) {
            return Err(crate::NativeStop::Entry(
                "compute parity does not supply browser traffic grants".into(),
            ));
        }
        let adapters =
            hirsel_compute::install_frames(&mut request.inputs, package, exports, state, true)?;
        let roots: Vec<_> = exports.iter().map(|e| e.definition.clone()).collect();
        let target = hirsel_core_layout::Target::from_triple(&options.target).ok_or_else(|| {
            crate::NativeStop::Entry(format!(
                "unsupported native compute target {}",
                options.target
            ))
        })?;
        self.compute_selection(
            request.clone(),
            package,
            &roots,
            state,
            &[],
            None,
            meter,
            BuildTarget::Native(target),
            false,
            None,
            Some(&adapters),
        )?;
        let mut entry = adapters[&roots[0]].definition.clone();
        entry.item_mut().name = "main".into();
        request.entry = Some(entry.clone());
        let checked = self.check(request, meter)?;
        checked.build_with_sources(&entry, options)
    }
}

impl ComputeSteps for Driver {
    fn compute_frames(
        &mut self,
        request: &mut CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        grants: &[GrantBinding],
        meter: &mut Meter,
    ) -> io::Result<BTreeMap<DefPath, Identity>> {
        request.capture_sources()?;
        let (source, _) = self.compute_selection(
            request.clone(),
            package,
            roots,
            state,
            grants,
            None,
            meter,
            BuildTarget::Wasm32,
            true,
            None,
            None,
        )?;
        hirsel_compute::install_frames(&mut request.inputs, package, &source.exports, state, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn compile_compute_boundary(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        kit: &ComputeKit,
        profile: ComputeProfile,
        goal: hirsel_core_ids::CodegenProfile,
        input_bytes: Option<u32>,
        symbols: Option<&mut Vec<RetainedSymbol>>,
        meter: &mut Meter,
    ) -> io::Result<(ComputeDescriptor, Vec<u8>)> {
        profile.admit(input_bytes)?;
        let mut request = request;
        let store = request.store.clone();
        let adapters = if input_bytes.is_some() {
            self.compute_frames(&mut request, package, roots, state, &[], meter)?
        } else {
            BTreeMap::new()
        };
        let mut units = Units::default();
        let (descriptor, map_key) = self.compute_selection(
            request,
            package,
            roots,
            state,
            &[],
            None,
            meter,
            BuildTarget::Wasm32,
            input_bytes.is_some(),
            Some(&mut units),
            Some(&adapters),
        )?;
        let exports = descriptor
            .exports
            .iter()
            .map(|export| {
                adapters
                    .get(&export.definition)
                    .cloned()
                    .unwrap_or_else(|| Identity::plain(export.definition.clone()))
            })
            .collect::<Vec<_>>();
        let public: Vec<_> = descriptor
            .exports
            .iter()
            .map(|e| Identity::plain(e.definition.clone()))
            .collect();
        let revisions = units.revisions(&public)?;
        let module = units.join(&exports)?;
        let Some(input_bytes) = input_bytes else {
            let build = module_build(self.compiler.0);
            let words = hirsel_llvm_lazy::core::compute::Boundary::Words;
            let linked = hirsel_compute::link(
                &module,
                &exports,
                kit,
                profile,
                words,
                &revisions,
                &build,
                None,
                &LINK_TOOLS,
            )?;
            return Ok((descriptor, linked.wasm));
        };
        let roles: Vec<u8> = descriptor
            .exports
            .iter()
            .map(ComputeExport::runtime_role)
            .collect();
        let packet_grants = descriptor.packet_grants();
        let boundary = hirsel_llvm_lazy::core::compute::Boundary::Frame {
            input_bytes,
            roles: &roles,
            map_key,
            packet_fixture: packet_grants,
        };
        let identities: Vec<_> = exports.iter().map(hirsel_compute::frame_metadata).collect();
        let fingerprints =
            hirsel_compute::descriptor_fingerprints(&units, &identities, &revisions)?;
        let section = hirsel_compute::descriptor_section(
            &descriptor,
            &module,
            &revisions,
            profile,
            input_bytes,
            fingerprints,
            map_key,
        )?;
        let pipeline = hirsel_llvm_lazy::core::compute::Pipeline::for_goal(goal)?;
        let key = hirsel_core_ids::encoding::key(
            "hirsel.compute.product.v4",
            &(
                &descriptor,
                profile,
                (input_bytes, &roles, map_key, packet_grants),
                kit.identity(
                    LINK_TOOLS.linker,
                    hirsel_host_tools::INSTALLED_LINKER_LIBRARY,
                    |path| crate::tool_inputs::recipe_file(path).map(|file| file.content),
                )?,
                hirsel_compute::LINK_PROFILE,
                pipeline.identity(),
                (self.compiler.0, crate::tool_inputs::llvm_library()?),
                &section,
            ),
        )?;
        let store = crate::Store::cas(&store)?;
        if symbols.is_none()
            && let Some(wasm) = store.get(key)?
        {
            hirsel_compute::validate_abi(&wasm, profile.memory_pages, packet_grants)?;
            hirsel_core_contained::compile::compute_descriptor(&wasm).map_err(io::Error::other)?;
            if !wasm.ends_with(&section) {
                return Err(io::Error::other(
                    "cached compute descriptor differs from checked product",
                ));
            }
            return Ok((descriptor, wasm));
        }
        let build = ModuleBuild {
            pipeline,
            cache: Some(ObjectCache::Store(&store)),
            ..module_build(self.compiler.0)
        };
        let mut wasm = hirsel_compute::link(
            &module,
            &exports,
            kit,
            profile,
            boundary,
            &revisions,
            &build,
            symbols,
            &LINK_TOOLS,
        )?
        .wasm;
        wasm.extend(section);
        store.put_keyed(key, &wasm)?;
        Ok((descriptor, wasm))
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_selection(
        &mut self,
        request: CheckRequest,
        package: &PackageId,
        roots: &[DefPath],
        state: Option<&DefPath>,
        grants: &[GrantBinding],
        cached: Option<&ComputeDescriptor>,
        meter: &mut Meter,
        target: BuildTarget,
        allow_packet_grants: bool,
        units: Option<&mut Units>,
        adapters: Option<&BTreeMap<DefPath, Identity>>,
    ) -> io::Result<(ComputeDescriptor, bool)> {
        let Some(first) = roots.first() else {
            return Err(io::Error::other("compute requires an explicit export"));
        };
        if !grants.is_empty() {
            return Err(io::Error::other(format!(
                "{first}: compute forbids launch grants"
            )));
        }
        let mut selection = Selection {
            roots,
            package,
            descriptor: None,
            target,
            allow_packet_grants,
            units,
            adapters,
            state,
        };
        let product = hirsel_core_ids::published::catch_io(|| {
            self.check_inner::<false>(
                request,
                meter,
                None,
                crate::AuthorityReport::None,
                &[],
                Some(&mut selection),
                crate::checked::CheckReuse::Ordinary,
            )?
            .product()
        })?;
        if let Some(d) = product.diagnostics.first() {
            return Err(io::Error::other(product.render_refusal(d)?));
        }
        if let Some(r) = product.resources.first() {
            return Err(io::Error::other(format!("{first}: {}", r.message)));
        }
        if !product.incomplete.is_empty() {
            return Err(io::Error::other(format!(
                "{first}: incomplete package check: {:?}",
                product.incomplete
            )));
        }
        let (descriptor, map_key) = selection.descriptor.ok_or_else(|| {
            io::Error::other(format!("{first}: compute declarations unavailable"))
        })?;
        if cached.is_some_and(|prior| prior != &descriptor) {
            return Err(io::Error::other(format!(
                "{first}: stale compute descriptor"
            )));
        }
        Ok((descriptor, map_key))
    }
}

impl Selection<'_> {
    fn check(
        &mut self,
        program: &Program<'_>,
        product: &CheckProduct,
        tests: &BTreeSet<hirsel_core_resolve::SourceId>,
    ) -> io::Result<()> {
        let mut exports = BTreeMap::new();
        let mut proof = walk::Proof::new(program, product, self.target, self.units.as_deref_mut());
        let worker = hirsel_core_eval::validate::prepare_program(
            "hirsel.compute-signature.v1",
            include_bytes!(concat!("../compute-signature.", "ir")),
            include_bytes!(concat!("../compute-signature.", "digest")),
        )
        .map_err(io::Error::other)?;
        let decide = |input| {
            let reply = worker(input)?;
            match reply.first() {
                Some(0) => Ok(reply),
                _ => Err(String::from_utf8_lossy(&reply).into_owned()),
            }
        };
        let mut opened = None;
        if let Some(path) = self.state {
            let mut input = vec![0];
            if let Some(decl) = program.decl(path) {
                input.extend([
                    (&path.0.package == self.package) as u8,
                    !decl.generics.is_empty() as u8,
                    (decl.repr == Repr::Own) as u8,
                    matches!(decl.body, DeclBody::Alias(_)) as u8,
                    decl.visibility.is_public() as u8,
                ]);
            }
            decide(input).map_err(io::Error::other)?;
        }
        for path in self.roots {
            if &path.0.package != self.package {
                return Err(io::Error::other(format!(
                    "{path}: export is outside the selected package"
                )));
            }
            let public = program.index.definitions().any(|(id, def)| {
                def.visibility.is_public()
                    && !def.site.source.is_some_and(|s| tests.contains(&s))
                    && program.index.definition_path(id) == *path
            });
            if !public {
                return Err(io::Error::other(format!(
                    "{path}: compute requires a public function"
                )));
            }
            if exports.contains_key(path) {
                let identity = path.definition_identity();
                return Err(io::Error::other(
                    hirsel_sdk::duplicate_stub_name(identity.as_bytes(), identity.as_bytes())
                        .to_string(),
                ));
            }
            let export = compute_export(
                program,
                path,
                self.state,
                &mut opened,
                self.allow_packet_grants,
                &mut proof.resolver,
                &decide,
            )?;
            exports.insert(path.clone(), export);
        }
        if self.state.is_some() {
            let callable = opened.is_some_and(|ty| authority::holds_function(program, ty));
            decide(vec![3, opened.is_some() as u8, callable as u8]).map_err(|why| {
                io::Error::other(match opened {
                    Some(ty) => format!("{why} {}", program.types.layout_name(&program.decls, ty)),
                    None => why,
                })
            })?;
        }
        proof.packet_grants = exports.values().any(|export| export.packet_grants);
        if let Some(adapters) = self.adapters {
            for (path, export) in &exports {
                proof.export(export, adapters.get(path))?;
            }
        }
        let mut exports: Vec<_> = exports.into_values().collect();
        exports.sort_by_cached_key(|export| export.definition.definition_identity());
        let identities: Vec<_> = exports
            .iter()
            .map(|export| export.definition.definition_identity())
            .collect();
        hirsel_sdk::check_export_keys(
            exports
                .iter()
                .zip(&identities)
                .map(|(export, identity)| (&export.key, identity.as_bytes())),
        )
        .map_err(|error| io::Error::other(error.to_string()))?;
        let (indirect, map_key) = proof.calls.finish()?;
        let bodies = proof.bodies.clone().into_iter().collect();
        // The host evaluates only these checked metadata functions. They never
        // become dispatch targets or link roots in the guest.
        for export in &exports {
            if let Some(entry) = self.adapters.and_then(|a| a.get(&export.definition)) {
                proof.export(export, Some(&hirsel_compute::frame_metadata(entry)))?;
            }
        }
        self.descriptor = Some((
            ComputeDescriptor {
                abi: 2,
                target: self.target.triple().into(),
                layout: self.target.layout_id().into(),
                features: if self.target == BuildTarget::Wasm32 {
                    BuildTarget::Wasm32
                        .llvm_features()
                        .split(',')
                        .map(|feature| feature.trim_start_matches('+').into())
                        .collect()
                } else {
                    Vec::new()
                },
                compiler: product.compiler.0,
                state: self.state.cloned(),
                exports,
                indirect,
                bodies,
            },
            map_key,
        ));
        Ok(())
    }
}

fn mentions(program: &Program<'_>, root: TyId, path: &DefPath) -> bool {
    let mut pending = vec![root];
    let mut seen = BTreeSet::new();
    while let Some(ty) = pending.pop() {
        if !seen.insert(ty) {
            continue;
        }
        match program.types.kind(ty) {
            TyKind::Tuple(items) => pending.extend(items),
            TyKind::Array(t, _) | TyKind::View(t) => pending.push(*t),
            TyKind::Anchored(t, root) => pending.extend([*t, *root]),
            TyKind::Fn(params, result, ..) => {
                pending.extend(params.iter().map(|(_, ty)| *ty));
                pending.push(*result);
            }
            TyKind::Adt(id, args) => {
                let decl = &program.decls[id.index()];
                if decl.path == *path {
                    return true;
                }
                pending.extend(args);
                match decl.body {
                    DeclBody::Alias(t) => pending.push(t),
                    _ => pending.extend(decl.all_fields().map(|field| field.ty)),
                }
            }
            _ => {}
        }
    }
    false
}

fn compute_export(
    program: &Program<'_>,
    path: &DefPath,
    state: Option<&DefPath>,
    opened: &mut Option<TyId>,
    allow_packet_grants: bool,
    resolver: &mut hirsel_core_materialize::Resolver,
    decide: &impl Fn(Vec<u8>) -> Result<Vec<u8>, String>,
) -> io::Result<ComputeExport> {
    let fail = |why: &str| io::Error::other(format!("{path}: {why}"));
    let function = program
        .function(path)
        .ok_or_else(|| fail("expected a function"))?;
    if let Some(how) = program.index.module_containment(function.site.module) {
        return Err(fail(&format!("{} foreign call", how.name())));
    }
    let plain = |ty| match program.types.kind(ty) {
        TyKind::Adt(id, args) if args.is_empty() => Some(&program.decls[id.index()].path),
        _ => None,
    };
    let direct = |ty| state.is_some() && plain(ty) == state;
    let contains = |ty| state.is_some_and(|s| mentions(program, ty, s));
    let result = function.result;
    let pair = match program.types.kind(result) {
        TyKind::Adt(id, args)
            if program.decls[id.index()].path.is_core("core.Result")
                && let [ok, err] = args.as_slice() =>
        {
            Some((*id, *ok, *err))
        }
        _ => None,
    };
    let mut input = vec![
        1,
        function.waits as u8,
        function.is_test as u8,
        !function.generics.is_empty() as u8,
        (!function.anchors.is_empty() || !function.region_anchors.is_empty()) as u8,
        allow_packet_grants as u8,
        direct(result) as u8,
        contains(result) as u8,
        pair.is_some_and(|(_, ok, _)| direct(ok)) as u8,
        pair.is_some_and(|(_, _, err)| contains(err)) as u8,
    ];
    for p in &function.params {
        input.extend([
            (p.mode == Mode::Mut) as u8,
            (p.mode == Mode::Take) as u8,
            direct(p.ty) as u8,
            contains(p.ty) as u8,
            plain(p.ty).is_some_and(|path| path.is_core("core.Secret")) as u8,
        ]);
    }
    let plan = decide(input).map_err(|why| fail(&why))?;
    let [0, role, skip, grants] = plan[..] else {
        return Err(fail("invalid compute signature plan"));
    };
    let role = match role {
        b'C' => Role::Call,
        b'S' => Role::Step,
        b'V' => Role::View,
        b'O' => Role::Open,
        _ => return Err(fail("invalid compute role")),
    };
    let params = &function.params[usize::from(skip)..];
    let mut codecs = BTreeSet::new();
    let admit = |ty| {
        let name = program.types.layout_name(&program.decls, ty);
        decide(vec![
            2,
            (authority::held_capabilities(program, ty) != 0) as u8,
            authority::holds_function(program, ty) as u8,
            matches!(
                program.kind(ty),
                Kind::Resource | Kind::Scoped | Kind::Region
            ) as u8,
        ])
        .map_err(|why| fail(&format!("{why} {name}")))?;
        Ok::<_, io::Error>(name)
    };
    let mut checked = |ty| {
        let name = admit(ty)?;
        schema::checked(program, ty, &mut codecs, resolver)
            .map_err(|why| fail(&schema::refused(&name, why)))
    };
    let parameters = params
        .iter()
        .map(|p| checked(p.ty))
        .collect::<io::Result<_>>()?;
    let result = if role == Role::Open {
        *opened = Some(pair.map_or(result, |(_, ok, _)| ok));
        let error = pair.map(|(id, _, err)| (id, err));
        let name = error
            .map(|(_, ty)| admit(ty))
            .transpose()?
            .unwrap_or_default();
        schema::opened(program, error, &mut codecs, resolver)
            .map_err(|why| fail(&schema::refused(&name, why)))?
    } else {
        checked(result)?
    };
    Ok(ComputeExport {
        definition: path.clone(),
        key: hirsel_sdk::ExportKey::from_components(
            path.0
                .modules
                .iter()
                .chain([&path.0.name])
                .cloned()
                .collect(),
        )
        .map_err(|error| io::Error::other(error.to_string()))?,
        role,
        packet_grants: grants == 1,
        modes: params.iter().map(|p| p.mode).collect(),
        parameter_names: params
            .iter()
            .map(|p| program.index.symbols.text(p.name).to_owned())
            .collect(),
        parameters,
        result,
        codecs,
    })
}

#[test]
fn compute_signature_keeps_state_out_of_open_errors() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    std::fs::create_dir(&app).unwrap();
    std::fs::write(
        app.join("main.hirsel"),
        r#"
pub type Machine { n: u64 }
pub type Fault { machines: List[Machine] }
pub fn start(n: u64) -> Result[Machine, u64] { Ok(Machine(n: n)) }
pub fn leak(n: u64) -> Result[Machine, Fault] { Ok(Machine(n: n)) }
"#,
    )
    .unwrap();
    let libraries = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let mut request = CheckRequest::program(&app, &libraries, &dir.path().join("store")).unwrap();
    request.entry = None;
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let path = |name| DefPath::from_full(&format!("local/app@1/main/{name}")).unwrap();
    let mut check = |name| {
        driver.check_compute(
            request.clone(),
            &crate::package("local/app"),
            &[path(name)],
            Some(&path("Machine")),
            &[],
            None,
            &mut Meter::new(false),
        )
    };
    assert_eq!(check("start").unwrap().exports[0].role, Role::Open);
    assert_eq!(
        check("leak").unwrap_err().to_string(),
        "local/app@1/main/leak: state type outside the state position"
    );
}
