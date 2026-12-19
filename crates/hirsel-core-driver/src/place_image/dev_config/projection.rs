use super::super::{
    AdmissionError, NativeStop, VerifiedRelease, activation, bind_module, runtime, wire,
};
use super::{DevProvider, StartupPlan, Supply, verify_config_digest};
use crate::code_admission::{BodySource, DevFrames, ExportClosure, limits};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_core_ir::{Arg, Callee, FuncId, Identity, Inst, Module, Param, PlaceTy};
use std::sync::Arc;

pub struct Startup {
    pub binding: hirsel_mod::DevBinding,
    pub plan: StartupPlan,
    pub supply: Supply,
}

const BOOTSTRAPS: [&str; 3] = [
    "checked_dev_bootstrap",
    "checked_dev_bind_bootstrap",
    "checked_dev_wire_bootstrap",
];
const SERVING: [&str; 3] = [
    "serve_checked",
    "serve_installed",
    "serve_installed_reattaching_front",
];
const STORE_HOSTED: &str = "store_hosted";

impl VerifiedRelease {
    pub fn checked_startup(
        mut self,
        frames: Option<&mut DevFrames>,
    ) -> Result<Option<Startup>, NativeStop> {
        let export = self.startup_export(frames, |id| {
            let name = id.definition.0.name.as_str();
            name == STORE_HOSTED || SERVING.contains(&name) || BOOTSTRAPS.contains(&name)
        })?;
        project(self.recipe(), &export, &self.source())
    }
}

fn invalid(why: &str) -> NativeStop {
    NativeStop::Entry(why.to_owned())
}

pub(in super::super) fn project(
    recipe: &wire::Recipe,
    export: &ExportClosure<impl Sized>,
    source: &Arc<BodySource>,
) -> Result<Option<Startup>, NativeStop> {
    let main = recipe
        .serve()
        .ok_or_else(|| invalid("missing Serve root"))?;
    let wire::Role::Serve(wire::Serve::Place(place)) = &main.role else {
        return Ok(None);
    };
    let toolchain = |p: &_| recipe.toolchain.binary_search(p).is_ok();
    // unbounded-ok: descriptor lookup only walks the previously admitted Serve closure.
    let budget = limits::local_budget();
    let debit = budget.debit();
    let load = |id: &Identity| -> Result<Module, NativeStop> {
        let unit = export
            .units
            .get(id)
            .ok_or_else(|| invalid("missing startup member"))?;
        let mut module = source.read_module(&unit.code)?;
        if !unit.values.is_empty() {
            hirsel_code_admission::bind_module_constants(&mut module, &unit.values);
        }
        bind_module(&mut module, unit.annex.shared_from(source), None);
        Ok(module)
    };
    let root = load(&main.identity)?;
    let [_, schema, config, _] = crate::placement::from_root(&root, FuncId(0), toolchain, &debit)
        .map_err(AdmissionError::from)?
        .ok_or_else(|| invalid("missing startup descriptor"))?;
    let configure = root.identity(root.functions[config.source.index()].instance);
    let literal = load(&configure)?;
    let (plan, digest) = frozen_plan(&literal, None)?;
    let dev_provider = plan.dev_provider();
    let mut provider = None;
    let mut constructor = None;
    let mut supply = None;
    let mut bindings = hirsel_native_link::module_link::Binding::default();
    let mut specialized = None;
    let mut startup_targets = rustc_hash::FxHashSet::default();
    for (id, &address) in export.addresses.iter() {
        let path = &id.definition;
        let name = path.0.name.as_str();
        let serves = name == STORE_HOSTED || SERVING.contains(&name);
        if !serves && !BOOTSTRAPS.contains(&name) {
            continue;
        }
        #[cfg(test)]
        crate::meter::trace::count("startup target package lookups", 1);
        if !crate::placement::runner_member(path, name, toolchain(&path.0.package)) {
            continue;
        }
        if serves && matches!(plan, StartupPlan::NoService) {
            return Err(invalid("NoService reaches a serving function"));
        }
        startup_targets.insert(address);
    }
    let mut ordered: Vec<_> = export
        .units
        .iter()
        .filter(|(_, unit)| {
            unit.has_pack_exports
                || unit
                    .dependencies
                    .iter()
                    .any(|dep| startup_targets.contains(dep))
        })
        .collect();
    ordered.sort_by_key(|(_, unit)| unit.code.pack);
    for (id, unit) in ordered {
        let module = load(id)?;
        if unit.has_pack_exports {
            activation::collect_bindings(&module, toolchain, &mut bindings)?;
            let mut found = None;
            activation::collect_dev_constructor(&module, toolchain, &mut found)?;
            if let Some(dev) = found {
                if constructor.replace(dev).is_some() {
                    return Err(invalid("duplicate dev constructor"));
                }
                supply = Some(checked_supply(&module, dev, &plan)?);
            }
        }
        for (caller, body, call) in module
            .functions
            .iter()
            .enumerate()
            .filter_map(|(i, f)| Some((i, f.body.as_ref()?)))
            .flat_map(|(i, body)| body.calls.iter().map(move |call| (i, body, call)))
        {
            let Callee::Direct(target) = call.callee else {
                continue;
            };
            let target =
                &module.instances[module.functions[target.index()].instance.index()].definition;
            let callee = |name: &str| {
                target.0.name == name
                    && crate::placement::runner_member(target, name, toolchain(&target.0.package))
            };
            let args = call
                .args
                .get(&body.pools.args)
                .ok_or_else(|| invalid("malformed startup operands"))?;
            let descriptor = |arg: &Arg| {
                let Arg::Value(value) = *arg else {
                    return Err(invalid("unnamed startup descriptor"));
                };
                let d = crate::placement::descriptor(&module, body, value, &debit)
                    .map_err(AdmissionError::from)?;
                Ok((
                    module.identity(module.functions[d.source.index()].instance),
                    d.name.to_vec(),
                ))
            };
            if callee(STORE_HOSTED) {
                let [.., cfg] = args else {
                    return Err(invalid("invalid Store startup operands"));
                };
                let (selected, name) = descriptor(cfg)?;
                if selected != configure || name != config.name {
                    return Err(invalid("Store configuration differs from startup"));
                }
            } else if SERVING.into_iter().any(callee) {
                let [_, _, _, cfg, provide, ..] =
                    &args[usize::from(module.signatures[call.signature.index()].dest.is_some())..]
                else {
                    return Err(invalid("invalid serving operands"));
                };
                let (selected, name) = descriptor(cfg)?;
                if selected != configure
                    || name != config.name
                    || provider
                        .replace(descriptor(provide)?)
                        .is_some_and(|prior| Some(&prior) != provider.as_ref())
                {
                    return Err(invalid(
                        "serving requires one provider and the root startup configuration",
                    ));
                }
            } else if caller == 0
                && BOOTSTRAPS.into_iter().any(callee)
                && crate::placement::runner_member(
                    &id.definition,
                    "dev_provider",
                    toolchain(&id.definition.0.package),
                )
            {
                if !dev_provider.is_some_and(|provider| callee(provider.bootstrap())) {
                    return Err(invalid("development bootstrap differs from startup plan"));
                }
                let descriptors = if !matches!(dev_provider, Some(DevProvider::Standard)) {
                    args
                } else {
                    let [rest @ .., Arg::Value(capture)] = args else {
                        return Err(invalid("invalid development bootstrap"));
                    };
                    let capture_ok = body.insts.iter().any(|inst| {
                        let Inst::FunctionRef { result, function } = inst else {
                            return false;
                        };
                        if result != capture {
                            return false;
                        }
                        let row = &module.functions[function.index()];
                        let path = &module.instances[row.instance.index()].definition;
                        if crate::placement::runner_member(
                            path,
                            "capture_dev_mint",
                            toolchain(&path.0.package),
                        ) {
                            return true;
                        }
                        if !crate::placement::runner_member(
                            path,
                            "capture_dev_mint$callable[dev]",
                            toolchain(&path.0.package),
                        ) {
                            return false;
                        }
                        let Some(adapter) = &row.body else {
                            return false;
                        };
                        let [call] = adapter.calls.as_slice() else {
                            return false;
                        };
                        let Callee::Direct(raw) = call.callee else {
                            return false;
                        };
                        let target = &module.instances
                            [module.functions[raw.index()].instance.index()]
                        .definition;
                        crate::placement::runner_member(
                            target,
                            "capture_dev_mint",
                            toolchain(&target.0.package),
                        )
                    });
                    if !capture_ok {
                        return Err(invalid("development bootstrap differs from startup"));
                    }
                    rest
                };
                let [.., declare, cfg, provide] = descriptors else {
                    return Err(invalid("invalid development bootstrap"));
                };
                let (selected, name) = descriptor(cfg)?;
                let (declared, declaration) = descriptor(declare)?;
                if selected != configure
                    || name != config.name
                    || declared != place.schema.identity
                    || declaration != schema.name
                    || specialized.replace(descriptor(provide)?).is_some()
                {
                    return Err(invalid("development bootstrap differs from startup"));
                }
            }
        }
    }
    if matches!(plan, StartupPlan::NoService) {
        if provider.is_some() || constructor.is_some() {
            return Err(invalid("NoService cannot serve or stage"));
        }
        return Ok(None);
    }
    if provider.is_none() {
        return Err(invalid("missing checked startup provider"));
    }
    if dev_provider.is_none() {
        return Ok(None);
    }
    let dev = constructor.ok_or_else(|| invalid("missing bound development constructor"))?;
    if provider != specialized {
        return Err(invalid("unproved development provider specialization"));
    }
    activation::admit_dev_constructor(
        &load(&place.activation.identity)?,
        FuncId(0),
        bindings.handoff,
        dev,
    )?;
    Ok(Some(Startup {
        binding: dev.into_binding(digest),
        plan,
        supply: supply.expect("checked constructor input"),
    }))
}

fn frozen_plan(
    literal: &Module,
    expected: Option<ContentHash>,
) -> Result<(StartupPlan, ContentHash), NativeStop> {
    let entry = FuncId(0);
    let sig = &literal.signatures[literal.functions[0].signature.index()];
    let ty = sig
        .dest
        .ok_or_else(|| invalid("missing frozen configuration result"))?;
    let body = literal.functions[0]
        .body
        .as_ref()
        .ok_or_else(|| invalid("missing startup configuration body"))?;
    let mut literals = body.insts.iter().filter_map(|inst| match inst {
        Inst::Carrier {
            kind: hirsel_core_ir::CarrierKind::Static { data, len },
            ..
        } => literal.statics[data.index()]
            .literal_bytes()
            .filter(|b| b.len() as u64 == *len),
        _ => None,
    });
    let bytes = literals
        .next()
        .ok_or_else(|| invalid("startup configuration is not frozen"))?;
    if literals.next().is_some()
        || !matches!(
            literal.types[ty.index()].held,
            Some(hirsel_core_layout::FieldTy::FrozenBytes)
        )
        || !sig.params.is_empty()
        || !sig.results.is_empty()
    {
        return Err(invalid("invalid startup configuration literal"));
    }
    let mut canonical = literal.clone();
    hirsel_core_check::dev_config::frozen::install(&mut canonical, entry, bytes.to_owned());
    if hirsel_core_ir::normal::encode(&canonical, entry).hash()
        != hirsel_core_ir::normal::encode(literal, entry).hash()
    {
        return Err(invalid(
            "startup configuration body differs from pinned literal",
        ));
    }
    let ty_hash = literal.closure(ty).hash;
    let digest = hirsel_core_check::dev_config::config_digest(ty_hash, bytes);
    if let Some(expected) = expected {
        verify_config_digest(ty_hash, expected, bytes).map_err(|why| invalid(&why.to_string()))?;
    }
    let plan = StartupPlan::decode(bytes).map_err(|why| invalid(&why.to_string()))?;
    Ok((plan, digest))
}

fn checked_supply(
    module: &Module,
    dev: activation::DevConstructor,
    plan: &StartupPlan,
) -> Result<Supply, NativeStop> {
    let (_, f) = module
        .functions
        .iter()
        .enumerate()
        .find(|(i, f)| {
            f.pack_export
                && f.body.is_some()
                && module.code_identity(FuncId(*i as u32)) == dev.constructor
        })
        .ok_or_else(|| invalid("missing dev constructor body"))?;
    let sig = &module.signatures[f.signature.index()];
    let Some(Param::Address {
        place: PlaceTy::Declared(row),
        ..
    }) = sig.params.last()
    else {
        return Err(invalid("missing dev supply"));
    };
    Supply::checked(module, *row, plan).ok_or_else(|| invalid("unsupported dev supply layout"))
}

impl Startup {
    /// Recover the proof from the exact recipe already admitted by the dev supervisor.
    /// The caller must install that recipe's module and verify its assembly digest.
    pub fn read_packed(
        code: &hirsel_code_admission::code_store::CodeStore,
        listed: wire::ObjectRef,
        decoded_bytes: u64,
        compiler: CompilerIdentity,
        plan: &hirsel_core_net::LaunchPlan,
        expected: hirsel_mod::DevBinding,
    ) -> Result<Self, String> {
        runtime::PackedLaunchProof::read(code, listed, decoded_bytes, compiler)?
            .into_startup(plan, expected)
    }

    pub(in super::super) fn from_packed(
        recipe: &wire::Recipe,
        root: &runtime::StoredMember,
        decoded_bytes: u64,
        expected: hirsel_mod::DevBinding,
        load: impl Fn(ContentHash, &Identity) -> Result<runtime::StoredMember, String>,
    ) -> Result<Self, String> {
        let main = recipe.serve().ok_or("missing Serve root")?;
        let wire::Role::Serve(wire::Serve::Place(place)) = &main.role else {
            return Err("missing Place activation".into());
        };
        let toolchain = |p: &_| recipe.toolchain.binary_search(p).is_ok();
        let budget = limits::listed_budget(decoded_bytes);
        let debit = budget.debit();
        let [_, _, config, _] =
            crate::placement::from_root(&root.body.module, FuncId(0), toolchain, &debit)
                .map_err(|e| e.to_string())?
                .ok_or("missing startup descriptor")?;
        let configure = root
            .body
            .identity(config.source, &debit)
            .map_err(|e| e.to_string())?;
        let literal = load(root.address(config.source)?, &configure)?;
        let (plan, digest) =
            frozen_plan(&literal.body.module, Some(expected.config)).map_err(|e| e.to_string())?;
        if matches!(plan, StartupPlan::NoService) {
            return Err("NoService cannot supply a serving root".into());
        }
        let active = load(place.activation.address, &place.activation.identity)?;
        let module = &active.body.module;
        let function = &module.functions[0];
        let table = module.signatures[function.signature.index()]
            .dest
            .ok_or("missing activation table")?;
        let mut refs = function
            .body
            .as_ref()
            .ok_or("missing activation body")?
            .insts
            .iter()
            .filter_map(|inst| {
                let Inst::FunctionRef { function, .. } = *inst else {
                    return None;
                };
                let path = &module.instances[module.functions[function.index()].instance.index()]
                    .definition
                    .0;
                (path.package.is_toolchain_runner(toolchain(&path.package))
                    && path.modules == ["runner"]
                    && path
                        .name
                        .split_once("$pack_export")
                        .is_some_and(|(source, _)| source == "bound_dev_handoff"))
                .then_some(function)
            });
        let adapter = refs.next().ok_or("missing bound development constructor")?;
        if refs.next().is_some() {
            return Err("ambiguous development constructor".into());
        }
        let identity = active
            .body
            .identity(adapter, &debit)
            .map_err(|e| e.to_string())?;
        let constructor = load(active.address(adapter)?, &identity)?;
        let module = &constructor.body.module;
        let mut found = None;
        activation::collect_dev_constructor(module, toolchain, &mut found)
            .map_err(|e| e.to_string())?;
        let dev = found.ok_or("missing development constructor")?;
        let binding = dev.into_binding(digest);
        if binding != expected || dev.table != active.body.module.closure(table).hash {
            return Err("image and admitted development constructor differ".into());
        }
        let supply = checked_supply(module, dev, &plan).map_err(|e| e.to_string())?;
        Ok(Self {
            binding,
            plan,
            supply,
        })
    }
}
