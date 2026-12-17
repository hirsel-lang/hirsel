use super::*;
use crate::dev_config::frozen::{address, finish};
use hirsel_core_front::{Local, UNIT, scalar};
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

pub(super) fn prepare(product: &mut CheckProduct, program: &Program) -> io::Result<()> {
    use crate::dev_config::{StartupPlan, evaluate_startup_frozen_bytes};
    use crate::instances::{DEFAULT_INSTANCE_LIMIT, InstanceLimit, InstanceSet, Units};
    let Some(place) = product.serving_selection.clone() else {
        return Ok(());
    };
    let registration = product.pack_exports[&place.registration].clone();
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
    let (module, entry) = Units::new(reached, set).joined(&id)?;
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
    let Some(provider) = provider(product, &place)? else {
        return if matches!(plan, StartupPlan::NoService) {
            Ok(())
        } else {
            Err(invalid())
        };
    };
    if matches!(plan, StartupPlan::NoService) {
        return Err(io::Error::other("NoService cannot supply a serving root"));
    }
    let Some(function) = program.function(&provider.definition) else {
        return Err(invalid());
    };
    if !function.generics.is_empty() || !place.schema.arguments.is_empty() {
        return Ok(());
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
    let plain = |t| t == UNIT || t == scalar(Scalar::U64);
    if !plain(s) || !plain(a) || !plain(p) {
        return Ok(());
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
        .ok_or_else(invalid)?;
    let mut local = Local::new(&program.types);
    let mut closed = |path: &DefPath, types: &[_]| {
        emitter
            .closed_function(program, &mut local, path, types)
            .map_err(io::Error::other)
    };
    let wrapper = closed(&path("dev_provider"), &[g, h, p])?;
    let bootstrap = closed(&path("checked_dev_bootstrap"), &[g, h, s, a, p])?;
    let capture = closed(&path("capture_dev_mint"), &[g, h, s])?;
    let mut descriptors = Vec::new();
    for selection in [&place.schema, &place.configure, &provider] {
        let function = closed(&selection.definition, &[])?;
        let name = program
            .function_code_identity(&selection.definition)
            .ok_or_else(invalid)?;
        descriptors.push((function, name));
    }
    emitter.seal();
    let mut module = emitter.module;
    specialize(&mut module, wrapper, bootstrap, capture, descriptors)?;
    let signature = module.functions[handoff.adapter.index()].signature;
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
    for entry in [wrapper, handoff.adapter, meta.adapter] {
        let mut unit = module.clone();
        for (i, f) in unit.functions.iter_mut().enumerate() {
            if i != entry.index()
                && [wrapper, handoff.adapter, meta.adapter]
                    .iter()
                    .any(|id| id.index() == i)
            {
                f.body = None;
            }
        }
        if entry == meta.adapter {
            let decl = product.pack_exports.get_mut(&place.registration).unwrap();
            decl.module = Arc::new(unit);
            decl.normal = Arc::default();
        } else {
            generated(product, &registration, unit, entry);
        }
    }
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
    capture: FuncId,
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
        || target.params.len() != sig.params.len() + 4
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
fn place(mut r: runner.Registry[(), ()]) -> Result[(), runner.RegisterError] {
    Ok(())
}
fn schema(mut d: store.Declare) -> Result[(), store.Error] {
    Ok(())
}
fn startup() -> FrozenBytes {
    runner.freeze_startup(runner.Fixed(runner.empty_startup(65536u64, 4u64, None)))
}
fn provide(plan: runner.Closed, take inputs: ()) -> Result[runner.StartupLive[(), (), (), ()], Exit] {
    runner.empty_live(plan, take inputs)
}
fn serve(entry: places.ServingEntry, a: Args, take base: runner.HostedBase[(), ()]) -> Result[(), Exit] waits {
    runner.serve_checked(entry, a, take base, code.describe(startup), code.describe(provide), (), None)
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
    let corpus = request.inputs.clone().load().unwrap();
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
    let program = Program::declare(&index, &modules);
    let mut product = (*product).clone();
    product.serving_selection = Some(place.clone());
    prepare(&mut product, &program).unwrap();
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
    let layout = crate::dev_config::Supply::checked(&module, *supply)
        .unwrap_or_else(|| panic!("unexpected supply shape {:?}", module.types[supply.index()]));
    assert!(layout.initialize(42, 0, 65536, 1000, None).is_some());
    assert!(layout.initialize(42, 0, 65536, 1000, Some(42)).is_none());
    let config = &product.startup_bodies[&Identity::plain(place.configure.definition)];
    let (encoded, mut frozen) = hirsel_core_ir::normal::retain(&config.module, config.adapter);
    let checked =
        crate::dev_config::evaluate_startup_frozen_bytes(&frozen, FuncId(0), Default::default())
            .unwrap();
    let plan = crate::dev_config::StartupPlan::decode(&checked.bytes).unwrap();
    let closed = plan.resolve(&[]).unwrap();
    assert_eq!((closed.n_place, closed.max_sessions), (65536, 4));
    crate::dev_config::frozen::install(&mut frozen, FuncId(0), checked.bytes);
    assert_eq!(
        encoded.hash(),
        hirsel_core_ir::normal::encode(&frozen, FuncId(0)).hash()
    );
}
