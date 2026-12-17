use super::*;
use crate::dev_config::frozen::{address, finish};
use crate::dev_config::{DevProvider, Supply, SupplyInput};
use hirsel_core_front::{Local, TyId, UNIT, has_bounds};
use hirsel_core_ir::{
    AddressBase, Arg, Body, CallId, CallSite, Callee, FuncId, Identity, Inst, Module, Param,
    PlaceTy, Pointee, PoolRange, Scalar, Static, StaticId, Ty, ValueId,
};

fn invalid() -> io::Error {
    io::Error::other("invalid checked serving constructor")
}

fn path(name: &str) -> DefPath {
    DefPath::from_full(&format!("runner@1/runner/{name}")).unwrap()
}

fn generated(product: &mut CheckProduct, decl: &PackExportDecl, module: Module, entry: FuncId) {
    let identity = module.identity(module.functions[entry.index()].instance);
    let mut generated = decl.clone();
    generated.activation = None;
    generated.root = entry;
    generated.adapter = entry;
    generated.path = identity.definition.clone();
    generated.normal = Arc::default();
    generated.module = Arc::new(module);
    product.startup_bodies.insert(identity, generated);
}

fn input_kinds(program: &Program, ty: TyId) -> io::Result<Vec<SupplyInput>> {
    use hirsel_core_front::{DeclBody, Role, TyRead, subst};
    let mut types = Local::new(&program.types);
    let mut leaves = Vec::new();
    let mut pending = vec![ty];
    let mut remaining = hirsel_core_front::TYPE_NODES;
    while let Some(next) = pending.pop() {
        remaining = remaining
            .checked_sub(1)
            .ok_or_else(|| unsupported(program, ty))?;
        match types.kind(next).clone() {
            TyKind::Unit => {}
            TyKind::Tuple(items) => pending.extend(items.into_iter().rev()),
            TyKind::Scalar(Scalar::U64) => leaves.push(SupplyInput::Word),
            TyKind::Adt(d, args) => {
                let decl = &program.decls[d.index()];
                if decl.role == Some(Role::Capability) {
                    let kind = hirsel_pkg::grant::kind_of_type(&decl.path.to_string())
                        .and_then(hirsel_core_ids::launch::GrantKind::from_tag)
                        .ok_or_else(|| unsupported(program, ty))?;
                    leaves.push(SupplyInput::Grant(kind));
                } else if let DeclBody::Record(fields) = &decl.body
                    && decl.role.is_none()
                    && decl.finalizer.is_none()
                    && !decl.summary.cycle
                {
                    for field in fields.iter().rev() {
                        pending.push(subst(&mut types, field.ty, &args));
                    }
                } else {
                    return Err(unsupported(program, ty));
                }
            }
            _ => return Err(unsupported(program, ty)),
        }
    }
    Ok(leaves)
}

fn unsupported(program: &Program, ty: TyId) -> io::Error {
    io::Error::other(format!(
        "unsupported development startup type {}",
        program
            .closed_type_text(ty)
            .unwrap_or_else(|| format!("{ty:?}"))
    ))
}

mod retained;
pub(super) use retained::Prepared;

pub(super) fn prepare(
    product: &mut CheckProduct,
    program: &Program,
    retained: Option<&mut Option<Prepared>>,
) -> io::Result<()> {
    use crate::dev_config::{StartupPlan, evaluate_startup_frozen_bytes};
    use crate::instances::{DEFAULT_INSTANCE_LIMIT, InstanceLimit, InstanceSet, Units};
    let Some(place) = product.serving_selection.clone() else {
        return Ok(());
    };
    let _phase = crate::meter::trace::span("startup constructor");
    let registration = product.pack_exports[&place.registration].clone();
    if let Some(prior) = retained.as_deref().and_then(Option::as_ref)
        && prior.restore(product, program, &place, &registration)
    {
        crate::meter::trace::count("startup constructors reused", 1);
        return Ok(());
    }
    let config = program
        .function(&place.configure.definition)
        .ok_or_else(invalid)?;
    if config.waits || !config.params.is_empty() || !config.generics.is_empty() {
        return Err(invalid());
    }
    let id = Identity::plain(config.path.clone());
    let mut set = InstanceSet::compact();
    let reached = product
        .instances_into(
            [id.clone()],
            InstanceLimit::fixed(DEFAULT_INSTANCE_LIMIT),
            &mut set,
        )
        .map_err(|why| io::Error::other(format!("startup configuration: {why:?}")))?;
    #[cfg(test)]
    {
        crate::meter::trace::count("startup constructor instances", reached.len() as u64);
        crate::meter::trace::count("startup constructor joins", 1);
    }
    let mut dependencies = retained.as_ref().map(|_| Vec::with_capacity(reached.len()));
    let (module, entry) = Units::new(reached, set).joined_with(&id, |identity, body| {
        retained::observe(&mut dependencies, identity, body)
    })?;
    let checked = evaluate_startup_frozen_bytes(&module, entry, Default::default())
        .map_err(io::Error::other)?;
    let plan = StartupPlan::decode(&checked.bytes).map_err(io::Error::other)?;
    let mut emitter = Emitter::new();
    let row = emitter
        .closed_function(program, &mut Local::new(&program.types), &config.path, &[])
        .map_err(io::Error::other)?;
    emitter.seal();
    crate::dev_config::frozen::install(&mut emitter.module, row, checked.bytes);
    hirsel_core_ir::wf::module(&emitter.module).map_err(io::Error::other)?;
    generated(product, &registration, emitter.module, row);
    let selected = provider(product, &place)?;
    let dev = match (selected.as_ref(), &plan) {
        (None, StartupPlan::NoService) => None,
        (None, _) => return Err(invalid()),
        (Some(_), StartupPlan::NoService) => {
            return Err(io::Error::other("NoService cannot supply a serving root"));
        }
        (Some(provider), plan) => plan.dev_provider().map(|kind| (provider, kind)),
    };
    let names = if dev.is_some() || dependencies.is_some() {
        descriptor_names(program, &place, selected.as_ref())
    } else {
        None
    };
    let memo = dependencies.and_then(|inputs| {
        Some((
            inputs,
            retained::selection(product, &place, names.as_ref()?)?,
        ))
    });
    if let Some((provider, kind)) = dev {
        generate(
            product,
            program,
            &place,
            &registration,
            &plan,
            (provider, kind),
            names,
        )?;
    }
    if let Some(slot) = retained {
        *slot = memo
            .map(|(inputs, key)| Prepared::capture(product, &place, &registration, key, inputs));
    }
    Ok(())
}

fn descriptor_names<'a>(
    program: &Program,
    place: &'a PlaceSelection,
    provider: Option<&'a ExportSelection>,
) -> Option<Vec<(&'a ExportSelection, Vec<u8>)>> {
    [&place.schema, &place.configure]
        .into_iter()
        .chain(provider)
        .map(|selection| {
            #[cfg(test)]
            crate::meter::trace::count("startup descriptor identities", 1);
            Some((
                selection,
                program.function_code_identity(&selection.definition)?,
            ))
        })
        .collect()
}

fn generate(
    product: &mut CheckProduct,
    program: &Program,
    place: &PlaceSelection,
    registration: &PackExportDecl,
    plan: &crate::dev_config::StartupPlan,
    (provider, dev): (&ExportSelection, DevProvider<'_>),
    names: Option<Vec<(&ExportSelection, Vec<u8>)>>,
) -> io::Result<()> {
    let Some(function) = program.function(&provider.definition) else {
        return Err(invalid());
    };
    if !function.generics.is_empty() || !place.schema.arguments.is_empty() {
        return Err(io::Error::other(format!(
            "unsupported generic startup provider {} or schema {}",
            provider.definition, place.schema.definition
        )));
    }
    let [_, input] = function.params.as_slice() else {
        return Err(invalid());
    };
    let TyKind::Adt(_, result) = program.types.kind(function.result) else {
        return Err(invalid());
    };
    let TyKind::Adt(live, types) = program.types.kind(*result.first().ok_or_else(invalid)?) else {
        return Err(invalid());
    };
    let &[g, h, s, a] = types.as_slice() else {
        return Err(invalid());
    };
    let p = input.ty;
    if matches!(dev, DevProvider::Wire)
        && let Some(ty) = [s, a, p].into_iter().find(|&ty| ty != UNIT)
    {
        return Err(unsupported(program, ty));
    }
    let inputs = input_kinds(program, p)?;
    if let DevProvider::Bind(closed) = dev {
        if s != g || a != UNIT {
            return Err(unsupported(program, if s != g { s } else { a }));
        }
        let Some((_, Ok(header))) = &product.native_entry else {
            return Err(invalid());
        };
        let factory = program
            .function(&place.factory.definition)
            .ok_or_else(invalid)?;
        if inputs.len() != closed.needs.len() {
            return Err(unsupported(program, p));
        }
        for (input, need) in inputs.iter().zip(&closed.needs) {
            let at = need.slot as usize;
            let name = hirsel_pkg::grant::kind(&need.kind).ok_or_else(invalid)?;
            let slot = header.parameters.get(at).ok_or_else(invalid)?;
            let param = factory.params.get(at).ok_or_else(invalid)?;
            if hirsel_pkg::grant::kind_of_type(&slot.ty) != Some(name)
                || program.closed_type_text(param.ty).as_ref() != Some(&slot.ty)
                || !matches!(input, SupplyInput::Grant(k) if *k as u8 == name)
            {
                return Err(io::Error::other(format!(
                    "startup input {} differs from {} at slot {at}",
                    program.closed_type_text(p).ok_or_else(invalid)?,
                    need.kind
                )));
            }
        }
    }
    if program.decls[live.index()].path != path("StartupLive")
        || !program
            .index
            .supplied_by_toolchain(&path("StartupLive").0.package)
    {
        return Err(invalid());
    }
    let mut emitter = Emitter::new();
    let registration_item = program
        .function_id(&place.registration.definition)
        .ok_or_else(invalid)?;
    let args = emitter
        .pack_selection(program, registration_item, &place.registration)
        .ok_or_else(invalid)?;
    let (meta, _) = emitter
        .emit_pack_activation(program, registration_item, &args)
        .ok_or_else(invalid)?;
    let handoff_item = program
        .function_id(&path("bound_dev_handoff"))
        .ok_or_else(invalid)?;
    let handoff = emitter
        .emit_in_process_root(program, handoff_item, &[g, h, p])
        .ok_or_else(|| unsupported(program, p))?;
    let mut local = Local::new(&program.types);
    let mut closed = |path: &DefPath, types: &[TyId]| {
        let function = program.function(path).ok_or_else(invalid)?;
        for (&ty, param) in types.iter().zip(&function.generics) {
            if has_bounds(&program.decls, &program.types, ty, &[]) & param.bounds != param.bounds {
                return Err(unsupported(program, ty));
            }
        }
        emitter
            .closed_function(program, &mut local, path, types)
            .map_err(io::Error::other)
    };
    let wrapper = closed(&path("dev_provider"), &[g, h, p])?;
    let bootstrap = path(dev.bootstrap());
    let (bootstrap, capture) = match dev {
        DevProvider::Bind(_) => (closed(&bootstrap, &[g, h, p])?, None),
        DevProvider::Wire => (closed(&bootstrap, &[g, h])?, None),
        DevProvider::Standard => (
            closed(&bootstrap, &[g, h, s, a, p])?,
            Some(closed(&path("capture_dev_mint"), &[g, h, s])?),
        ),
    };
    let names = names.ok_or_else(invalid)?;
    let mut descriptors = Vec::with_capacity(names.len());
    for (selection, name) in names {
        descriptors.push((closed(&selection.definition, &[])?, name));
    }
    emitter.seal();
    let mut module = emitter.module;
    specialize(&mut module, wrapper, bootstrap, capture, descriptors)?;
    let signature = module.functions[handoff.adapter.index()].signature;
    let Some(Param::Address {
        place: PlaceTy::Declared(row),
        ..
    }) = module.signatures[signature.index()].params.last()
    else {
        return Err(invalid());
    };
    let supply = Supply::checked(&module, *row, plan).ok_or_else(|| unsupported(program, p))?;
    if supply.input_kinds() != inputs {
        return Err(unsupported(program, p));
    }
    let ty = Ty::Ptr(module.intern_pointee(Pointee::Function(signature)));
    let body = module.functions[meta.adapter.index()]
        .body
        .as_mut()
        .ok_or_else(invalid)?;
    let result = ValueId(body.values.len() as u32);
    body.values.push(ty);
    let block = body.blocks.last_mut().ok_or_else(invalid)?;
    if block.insts.start as usize + block.insts.len as usize != body.insts.len() {
        return Err(invalid());
    }
    body.insts.push(Inst::FunctionRef {
        result,
        function: handoff.adapter,
    });
    body.inst_anchors.push(None);
    block.insts.len += 1;
    hirsel_core_ir::wf::module(&module).map_err(io::Error::other)?;
    let entries = [wrapper, handoff.adapter];
    let bodies = entries.map(|entry| module.functions[entry.index()].body.take());
    let activation = module.functions[meta.adapter.index()].body.take();
    for (entry, body) in entries.into_iter().zip(bodies) {
        #[cfg(test)]
        crate::meter::trace::count("startup module copies", 1);
        let mut unit = module.clone();
        unit.functions[entry.index()].body = body;
        generated(product, registration, unit, entry);
    }
    module.functions[meta.adapter.index()].body = activation;
    let decl = product.pack_exports.get_mut(&place.registration).unwrap();
    decl.module = Arc::new(module);
    decl.normal = Arc::default();
    Ok(())
}

fn provider(product: &CheckProduct, place: &PlaceSelection) -> io::Result<Option<ExportSelection>> {
    let mut pending = vec![place.factory.definition.clone()];
    let mut seen = BTreeSet::new();
    let mut provider = None;
    // unbounded-ok: descriptor lookup only walks CoreIR already built by this check.
    let budget = hirsel_code_admission::limits::local_budget();
    while let Some(path) = pending.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let Some(def) = product.definitions.get(&path) else {
            continue;
        };
        let m = def.ir()?;
        let checked = |target: &DefPath, name| {
            crate::placement::runner_member(
                target,
                name,
                product.index.supplied_by_toolchain(&target.0.package),
            )
        };
        let serving = |target: &DefPath| {
            [
                "serve_checked",
                "serve_installed",
                "serve_installed_reattaching_front",
            ]
            .into_iter()
            .any(|name| checked(target, name))
        };
        for f in &m.functions {
            let target = &m.instances[f.instance.index()].definition;
            if f.body.is_none() && !product.index.supplied_by_toolchain(&target.0.package) {
                pending.push(target.clone());
            }
        }
        for body in m.functions.iter().filter_map(|f| f.body.as_ref()) {
            for call in &body.calls {
                let Callee::Direct(f) = call.callee else {
                    continue;
                };
                let target = &m.instances[m.functions[f.index()].instance.index()].definition;
                if !serving(target) && !checked(target, "store_hosted") {
                    continue;
                }
                let args = call.args.get(&body.pools.args).ok_or_else(invalid)?;
                let offset = usize::from(m.signatures[call.signature.index()].dest.is_some());
                let args = args.get(offset..).ok_or_else(invalid)?;
                let descriptor = |v| {
                    let d = crate::placement::descriptor(m, body, v, &budget.debit())
                        .map_err(|_| invalid())?;
                    let selected = ExportSelection::from_descriptor(d.name).ok_or_else(invalid)?;
                    if m.instances[m.functions[d.source.index()].instance.index()].definition
                        != selected.definition
                    {
                        return Err(invalid());
                    }
                    Ok(selected)
                };
                if checked(target, "store_hosted") {
                    let [_, _, Arg::Value(cfg)] = args else {
                        return Err(invalid());
                    };
                    if descriptor(*cfg)? != place.configure {
                        return Err(io::Error::other(
                            "Store requires the root startup configuration",
                        ));
                    }
                    continue;
                }
                let [_, _, _, Arg::Value(cfg), Arg::Value(provide), ..] = args else {
                    return Err(invalid());
                };
                let selected = descriptor(*provide)?;
                if descriptor(*cfg)? != place.configure
                    || provider
                        .replace(selected.clone())
                        .is_some_and(|prior| prior != selected)
                {
                    return Err(io::Error::other(
                        "conflicting startup configuration or provider",
                    ));
                }
            }
        }
    }
    Ok(provider)
}

fn callable(
    module: &mut Module,
    raw: FuncId,
    parameter: Param,
    descriptor: bool,
) -> io::Result<FuncId> {
    use hirsel_core_ir::{InstanceId, Loan, TokenKind};
    let pt = parameter.pointee().ok_or_else(invalid)?;
    let signature = match (&module.pointees[pt.index()], descriptor) {
        (Pointee::Descriptor(sig), true) | (Pointee::Function(sig), false) => *sig,
        _ => return Err(io::Error::other("expected typed startup callable")),
    };
    let direct = module.functions[raw.index()].signature;
    if signature == direct {
        return Ok(raw);
    }
    let sig = module.signatures[signature.index()].clone();
    let target = &module.signatures[direct.index()];
    let Some((
        Param::Borrow {
            pt,
            loan: Loan::View,
        },
        forwarded,
    )) = sig.params.split_first()
    else {
        return Err(invalid());
    };
    if module.pointees[pt.index()] != Pointee::Token(TokenKind::Env)
        || forwarded != target.params
        || sig.dest != target.dest
        || sig.dest.is_none()
        || !sig.results.is_empty()
        || !target.results.is_empty()
    {
        return Err(io::Error::other(format!(
            "incompatible startup callable {:?}: {sig:?} vs {target:?}",
            module.instances[module.functions[raw.index()].instance.index()].definition
        )));
    }
    let mut adapter = module.functions[raw.index()].clone();
    let mut instance = module.instances[adapter.instance.index()].clone();
    instance
        .definition
        .item_mut()
        .name
        .push_str("$callable[dev]");
    adapter.instance = InstanceId(module.instances.len() as u32);
    adapter.signature = signature;
    module.instances.push(instance);
    let id = FuncId(module.functions.len() as u32);
    module.functions.push(adapter);
    let mut body = Body::default();
    let mut args = arguments(module, &mut body, &sig);
    args.remove(1);
    let inputs = body.values.len() as u32;
    body.calls.push(CallSite {
        callee: Callee::Direct(raw),
        signature: direct,
        args: PoolRange::push(&mut body.pools.args, args),
        results: PoolRange::EMPTY,
        fail: None,
        cold: false,
    });
    body.insts.push(Inst::Call { call: CallId(0) });
    finish(module, id, body, inputs);
    Ok(id)
}

fn arguments(module: &mut Module, body: &mut Body, sig: &hirsel_core_ir::Signature) -> Vec<Arg> {
    let mut args = Vec::new();
    body.insts.push(Inst::Step { fail: None });
    let dest = PlaceTy::Declared(sig.dest.unwrap());
    body.values
        .push(Ty::Ptr(module.intern_pointee(Pointee::Place(dest))));
    args.push(Arg::Address(address(
        body,
        AddressBase::Value(ValueId(0)),
        dest,
        &[],
    )));
    for &param in &sig.params {
        let v = ValueId(body.values.len() as u32);
        body.values
            .push(param.word(|place| Ty::Ptr(module.intern_pointee(Pointee::Place(place)))));
        args.push(match param {
            Param::Address { place, .. } => {
                Arg::Address(address(body, AddressBase::Value(v), place, &[]))
            }
            _ => Arg::Value(v),
        });
    }
    args
}

fn specialize(
    module: &mut Module,
    wrapper: FuncId,
    bootstrap: FuncId,
    capture: Option<FuncId>,
    descriptors: Vec<(FuncId, Vec<u8>)>,
) -> io::Result<()> {
    let mut body = Body::default();
    let signature = module.functions[bootstrap.index()].signature;
    let target = module.signatures[signature.index()].clone();
    let sig = module.signatures[module.functions[wrapper.index()].signature.index()].clone();
    if sig.dest.is_none()
        || sig.dest != target.dest
        || !sig.results.is_empty()
        || !target.results.is_empty()
        || target.params.len() != sig.params.len() + 3 + usize::from(capture.is_some())
        || !target.params.starts_with(&sig.params)
        || descriptors.len() != 3
    {
        return Err(invalid());
    }
    let mut args = arguments(module, &mut body, &sig);
    let inputs = body.values.len() as u32;
    for (raw, bytes) in descriptors {
        let function = callable(module, raw, target.params[args.len() - 1], true)?;
        let identity = StaticId(module.statics.len() as u32);
        module.statics.push(Static::Bytes { align: 1, bytes });
        let ty = Ty::Ptr(module.intern_pointee(Pointee::Descriptor(
            module.functions[function.index()].signature,
        )));
        let result = ValueId(body.values.len() as u32);
        body.values.push(ty);
        body.insts.push(Inst::DescriptorRef {
            result,
            function,
            identity,
            spawn: None,
        });
        args.push(Arg::Value(result));
    }
    if let Some(capture) = capture {
        let capture = callable(module, capture, target.params[args.len() - 1], false)?;
        let result = ValueId(body.values.len() as u32);
        body.values
            .push(Ty::Ptr(module.intern_pointee(Pointee::Function(
                module.functions[capture.index()].signature,
            ))));
        body.insts.push(Inst::FunctionRef {
            result,
            function: capture,
        });
        args.push(Arg::Value(result));
    }
    body.calls.push(CallSite {
        callee: Callee::Direct(bootstrap),
        signature,
        args: PoolRange::push(&mut body.pools.args, args),
        results: PoolRange::EMPTY,
        fail: None,
        cold: false,
    });
    body.insts.push(Inst::Call { call: CallId(0) });
    finish(module, wrapper, body, inputs);
    Ok(())
}

#[test]
fn materializes_bound_handoff_with_checked_runner_descriptors() {
    use crate::{CheckRequest, Driver, Meter};
    use hirsel_core_front::ModuleInput;
    use hirsel_core_resolve::{CapturedSource, ModuleSource};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let mut request = CheckRequest::program(
        &root.join("core/programs/runner"),
        &root.join("core"),
        dir.path(),
    )
    .unwrap();
    request.entry = None;
    let runner = request
        .inputs
        .packages
        .iter_mut()
        .find(|p| p.package == path("no_service").0.package)
        .unwrap();
    runner.sources.push(ModuleSource {
        package_path: None, foreign: None,
        captured: Some(CapturedSource { bytes: br#"
fn place(mut r: runner.Registry[Grant, ()]) -> Result[(), runner.RegisterError] {
    Ok(())
}
fn schema(mut d: store.Declare) -> Result[(), store.Error] {
    Ok(())
}
fn startup() -> FrozenBytes {
    runner.freeze_startup(runner.Fixed(runner.empty_startup(65536u64, 4u64, None)))
}
fn provide(plan: runner.Closed, take inputs: ()) -> Result[runner.StartupLive[Grant, (), (), ()], Exit] {
    runner.empty_live(plan, take inputs)
}
fn serve(entry: places.ServingEntry, a: Args, take base: runner.HostedBase[Grant, ()]) -> Result[(), Exit] waits {
    runner.serve_checked(entry, a, take base, code.describe(startup), code.describe(provide), (), None)
}
type Grant: send { key: Latest[u8] }
type Inputs: send { web: Dir, clock: Clock, errors: Stderr }
fn sessions() -> u64 { 4u64 }
fn bind_startup() -> FrozenBytes {
    let mut plan = runner.empty_startup(65536u64, sessions(), None)
    plan.needs = [
        runner.ProviderNeed(slot: 1u32, kind: "Dir", purpose: "http_fallback", operations: ["read"]),
        runner.ProviderNeed(slot: 3u32, kind: "Clock", purpose: "bind_verifier", operations: ["wall_ms"]),
        runner.ProviderNeed(slot: 8u32, kind: "Stderr", purpose: "http_errors", operations: ["write"]),
    ]
    plan.wire = Some(runner.GroupFact(
        mode: "DeadlineOnly", identities: [b"verify"], entries: list.new(), routes: list.new(),
        slots: list.new(), limits: [("bind_bytes", 262144u64), ("bind_steps", 1048576u64)],
    ))
    plan.http = Some(runner.fallback_http_fact(list.new(), [1u32, 8u32]))
    plan.bind = Some(runner.MintFact(
        identity: b"mint", mint_bytes: 65536u64, mint_steps: 1048576u64, slots: [3u32],
    ))
    runner.freeze_startup(runner.Fixed(take plan))
}
fn record_provider(plan: runner.Closed, take inputs: Inputs) -> Result[runner.StartupLive[Grant, (), Grant, ()], Exit] {
    runner.empty_live(plan, ())
}
fn other_provider(plan: runner.Closed, take inputs: Inputs) -> Result[runner.StartupLive[Grant, (), Grant, ()], Exit] {
    runner.empty_live(plan, ())
}
fn header(d: Dir, web: Dir, n: Net, c: Clock, r: Random, t: Tasks, a: Args, p: Process, err: Stderr) -> Result[(), Exit] {
    Ok(())
}
fn record_serve(d: Dir, web: Dir, n: Net, c: Clock, r: Random, t: Tasks, a: Args, p: Process, err: Stderr,
    entry: places.ServingEntry, take base: runner.HostedBase[Grant, ()]) -> Result[(), Exit] waits {
    runner.serve_checked(entry, a, take base, code.describe(bind_startup), code.describe(record_provider),
        Inputs(web: web, clock: c, errors: err), None)
}
type Unsupported: send { data: Bytes }
fn unsupported_provider(plan: runner.Closed, take inputs: Unsupported) -> Result[runner.StartupLive[Grant, (), (), ()], Exit] {
    runner.empty_live(plan, ())
}
fn unsupported_serve(entry: places.ServingEntry, a: Args, take base: runner.HostedBase[Grant, ()]) -> Result[(), Exit] waits {
    runner.serve_checked(entry, a, take base, code.describe(startup), code.describe(unsupported_provider), Unsupported(data: list.new()), None)
}
fn cold_startup() -> FrozenBytes {
    let mut plan = runner.empty_startup(65536u64, 4u64, None)
    plan.needs = [runner.ProviderNeed(slot: 0u32, kind: "Net", purpose: "attempt", operations: ["connect"])]
    plan.triggers = Some(runner.GroupFact(
        mode: "Triggers", identities: list.new(), entries: list.new(), routes: list.new(),
        slots: list.new(), limits: list.new(),
    ))
    plan.attempt = Some(runner.MintFact(
        identity: b"issue", mint_bytes: 65536u64, mint_steps: 1048576u64, slots: [0u32],
    ))
    runner.freeze_startup(runner.Fixed(take plan))
}
fn cold_serve(entry: places.ServingEntry, a: Args, take base: runner.HostedBase[Grant, ()]) -> Result[(), Exit] waits {
    runner.serve_checked(entry, a, take base, code.describe(cold_startup), code.describe(unsupported_provider), Unsupported(data: list.new()), None)
}
"#.to_vec().into(), name: None, on_disk: false, test: true }),
        file: dir.path().join("startup_fixture.hirsel"),
        modules: vec!["startup_fixture".into()], signatures: false
    });
    let selected = |name| {
        ExportSelection::plain(
            DefPath::from_full(&format!("runner@1/startup_fixture/{name}")).unwrap(),
        )
    };
    let place = PlaceSelection {
        registration: selected("place"),
        schema: selected("schema"),
        configure: selected("startup"),
        factory: selected("serve"),
    };
    let edited = retained::edited_bodies(
        request.clone(),
        &place.registration,
        [
            selected("sessions").definition,
            selected("record_serve").definition,
        ],
    );
    let inputs = request.inputs.clone();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check_pack_exports(
            request,
            std::slice::from_ref(&place.registration),
            &mut Meter::new(false),
        )
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    let corpus = inputs.load().unwrap();
    let parsed = corpus.parse();
    let index = corpus.index(&parsed);
    let modules = corpus
        .sources
        .iter()
        .zip(parsed.files)
        .enumerate()
        .map(|(i, (source, output))| ModuleInput {
            id: index.module(&source.module).unwrap(),
            source: SourceId(i as u32),
            syntax: output.syntax.into(),
        })
        .collect::<Vec<_>>();
    let mut program = Program::declare(&index, &modules);
    let bind = PlaceSelection {
        registration: place.registration.clone(),
        schema: selected("schema"),
        configure: selected("bind_startup"),
        factory: selected("record_serve"),
    };
    let header =
        crate::entry_binding::bind_entry(&mut program, &selected("header").definition, false);
    let mut cold = (*product).clone();
    cold.serving_selection = Some(PlaceSelection {
        factory: selected("cold_serve"),
        configure: selected("cold_startup"),
        ..place.clone()
    });
    prepare(&mut cold, &program, None).unwrap();
    assert!(
        cold.startup_bodies
            .contains_key(&Identity::plain(selected("cold_startup").definition))
    );
    assert!(
        !cold
            .startup_bodies
            .values()
            .any(|f| f.path == path("bound_dev_handoff$pack_export"))
    );
    drop(cold);
    let mut candidate = (*product).clone();
    candidate.serving_selection = Some(PlaceSelection {
        factory: selected("unsupported_serve"),
        ..place.clone()
    });
    let refusal = prepare(&mut candidate, &program, None).unwrap_err();
    assert_eq!(
        refusal.to_string(),
        "unsupported development startup type runner@1/startup_fixture/Unsupported"
    );
    drop(candidate);
    let mut candidate = (*product).clone();
    candidate.serving_selection = Some(bind.clone());
    candidate.native_entry = Some(header);
    retained::check_edits(&mut candidate, &program, &bind, edited);
    let wrapper = candidate
        .startup_bodies
        .values()
        .find(|f| f.path == path("dev_provider"))
        .unwrap();
    let m = &wrapper.module;
    let body = m.functions[wrapper.adapter.index()].body.as_ref().unwrap();
    assert!(
        matches!(body.calls.as_slice(), [call] if matches!(call.callee, Callee::Direct(id) if m.instances[m.functions[id.index()].instance.index()].definition == path("checked_dev_bind_bootstrap")))
    );
    assert!(
        !body
            .insts
            .iter()
            .any(|i| matches!(i, Inst::FunctionRef { .. }))
    );
    let adapter = candidate
        .startup_bodies
        .values()
        .find(|f| f.path == path("bound_dev_handoff$pack_export"))
        .unwrap();
    let m = &adapter.module;
    let function = &m.functions[adapter.adapter.index()];
    assert!(function.pack_export);
    let sig = &m.signatures[function.signature.index()];
    let Some(Param::Address {
        place: PlaceTy::Declared(row),
        ..
    }) = sig.params.last()
    else {
        panic!("{sig:?}")
    };
    let config = &candidate.startup_bodies[&Identity::plain(bind.configure.definition)];
    let (_, frozen) = hirsel_core_ir::normal::retain(&config.module, config.adapter);
    let checked =
        crate::dev_config::evaluate_startup_frozen_bytes(&frozen, FuncId(0), Default::default())
            .unwrap();
    let plan = crate::dev_config::StartupPlan::decode(&checked.bytes).unwrap();
    let mut closed = plan.resolve(&[]).unwrap().clone();
    assert!(closed.is_bind_fallback());
    closed.needs.swap(0, 1);
    assert!(!closed.is_bind_fallback());
    closed.needs.swap(0, 1);
    closed.needs[0].operations[0] = "write".into();
    assert!(!closed.is_bind_fallback());
    let supply = Supply::checked(m, *row, &plan).unwrap();
    use SupplyInput::Grant;
    use hirsel_core_ids::launch::GrantKind::{Clock, Dir, Stderr};
    assert_eq!(
        supply.input_kinds(),
        &[Grant(Dir), Grant(Clock), Grant(Stderr)]
    );
    assert!(supply.initialize(5, 0, 65536, 23, &[11, 22]).is_none());
    assert!(supply.initialize(5, 0, 65536, 23, &[11, 0, 33]).is_none());
    let words = supply.initialize(5, 0, 65536, 23, &[11, 22, 33]).unwrap();
    let bytes = words
        .into_iter()
        .flat_map(u64::to_le_bytes)
        .collect::<Vec<_>>();
    let recipes = hirsel_core_layout::compute(&m.types).unwrap();
    let value = hirsel_core_ir::static_data::read_value(
        &hirsel_core_layout::FieldTy::Inline(hirsel_core_layout::TypeRef(row.0)),
        &bytes,
        &m.types,
        &recipes,
    );
    use hirsel_core_ir::StaticValue::{Bits, Fields};
    assert_eq!(
        value,
        Fields {
            case: None,
            fields: vec![
                Bits(5),
                Bits(0),
                Bits(65536),
                Bits(23),
                Fields {
                    case: Some(1),
                    fields: vec![Fields {
                        case: None,
                        fields: vec![Bits(11), Bits(22), Bits(33)]
                    }]
                }
            ]
        }
    );
    drop(candidate);
    let mut product = Arc::unwrap_or_clone(product);
    product.serving_selection = Some(place.clone());
    prepare(&mut product, &program, None).unwrap();
    drop(program);
    drop(modules);
    drop(index);
    drop(corpus);
    let decl = &product.pack_exports[&place.registration];
    let id = decl
        .module
        .identity(decl.module.functions[decl.adapter.index()].instance);
    let units = product
        .units([id.clone()], crate::InstanceLimit::fixed(65536))
        .unwrap();
    let (module, _) = units.joined(&id).unwrap();
    hirsel_core_ir::wf::module(&module).unwrap();
    let function = |name| {
        module
            .functions
            .iter()
            .find(|f| module.instances[f.instance.index()].definition == path(name))
            .unwrap()
    };
    let wrapper = function("dev_provider").body.as_ref().unwrap();
    let bootstrap = function("checked_dev_bootstrap");
    assert!(
        matches!(wrapper.calls.as_slice(), [call] if matches!(call.callee, Callee::Direct(target) if module.functions[target.index()].instance == bootstrap.instance))
    );
    let adapter = function("bound_dev_handoff$pack_export");
    assert!(adapter.pack_export);
    let sig = &module.signatures[adapter.signature.index()];
    let [
        Param::Address {
            loan: hirsel_core_ir::Loan::Mut,
            ..
        },
        Param::Value(Ty::Scalar(Scalar::U64)),
        Param::Address {
            place: PlaceTy::Declared(supply),
            loan: hirsel_core_ir::Loan::Mut,
        },
    ] = sig.params.as_slice()
    else {
        panic!("invalid handoff signature {sig:?}");
    };
    let config = &product.startup_bodies[&Identity::plain(place.configure.definition)];
    let (encoded, mut frozen) = hirsel_core_ir::normal::retain(&config.module, config.adapter);
    let checked =
        crate::dev_config::evaluate_startup_frozen_bytes(&frozen, FuncId(0), Default::default())
            .unwrap();
    let plan = crate::dev_config::StartupPlan::decode(&checked.bytes).unwrap();
    let layout = crate::dev_config::Supply::checked(&module, *supply, &plan)
        .unwrap_or_else(|| panic!("unexpected supply shape {:?}", module.types[supply.index()]));
    assert!(layout.initialize(42, 0, 65536, 1000, &[]).is_some());
    assert!(layout.initialize(42, 0, 65536, 1000, &[42]).is_none());
    let closed = plan.resolve(&[]).unwrap();
    assert_eq!((closed.n_place, closed.max_sessions), (65536, 4));
    crate::dev_config::frozen::install(&mut frozen, FuncId(0), checked.bytes);
    assert_eq!(
        encoded.hash(),
        hirsel_core_ir::normal::encode(&frozen, FuncId(0)).hash()
    );
}
