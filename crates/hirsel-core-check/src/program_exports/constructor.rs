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
