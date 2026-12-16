use super::*;

use hirsel_core_materialize::Resolver;

pub(super) struct Dependencies {
    pub objects: Vec<super::super::ObjectProduct>,
    pub items: BTreeSet<DefPath>,
    pub revisions: BTreeMap<Identity, ContentHash>,
    pub addresses: Vec<ContentHash>,
    /// The closed binding adapters an activation's instances define.
    pub binding: Option<link::Binding>,
    pub local_callables: Vec<(ContentHash, String)>,
}

use hirsel_mod::BindingOperation;

const CANDIDATES: &[(&str, BindingOperation)] = &[
    ("bound_compute", BindingOperation::Compute),
    ("bound_granted", BindingOperation::Granted),
    ("bound_transact", BindingOperation::TransactLocal),
    ("bound_serve", BindingOperation::TransactServe),
    ("bound_resume", BindingOperation::TransactResume),
    ("bound_trigger", BindingOperation::TransactTrigger),
    ("bound_transact_attempt", BindingOperation::TransactAttempt),
    ("bound_query", BindingOperation::Query),
    ("bound_event", BindingOperation::Query),
    ("bound_fenced", BindingOperation::FencedAttempt),
];
const ACCESSORS: [&str; 3] = ["bound_fact", "bound_key", "bound_release"];
const DEV_HANDOFF: &str = "bound_dev_handoff";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::native) struct DevConstructor {
    pub constructor: ContentHash,
    pub table: ContentHash,
    pub supply: ContentHash,
    pub output: ContentHash,
}

impl DevConstructor {
    pub(in crate::native) fn into_binding(self, config: ContentHash) -> hirsel_mod::DevBinding {
        hirsel_mod::DevBinding {
            config,
            constructor: self.constructor,
            table: self.table,
            supply: self.supply,
            output: self.output,
        }
    }
}

struct PlaceLayout {
    capture_type: hirsel_core_ir::TypeId,
    size: u32,
    align: u32,
    plain: bool,
}

fn first_place(
    module: &hirsel_core_ir::Module,
    function: hirsel_core_ir::FuncId,
) -> Result<PlaceLayout, NativeStop> {
    let signature = &module.signatures[module.functions[function.index()].signature.index()];
    // The adapter's context and result place precede the entry's own parameters.
    let row = signature
        .params
        .iter()
        .find_map(|param| match param {
            hirsel_core_ir::Param::Address {
                place: hirsel_core_ir::PlaceTy::Declared(row),
                ..
            } => Some(*row),
            _ => None,
        })
        .ok_or_else(|| build_error("a binding adapter takes no declared place"))?;
    let recipes = hirsel_core_layout::compute(&module.types)
        .map_err(|e| build_error(format_args!("binding capture layout: {e:?}")))?;
    let (size, align, _) = hirsel_core_layout::field_size(
        &module.types,
        &recipes,
        &hirsel_core_layout::FieldTy::Inline(hirsel_core_layout::TypeRef(row.0)),
    );
    let narrow = |n: u64| {
        u32::try_from(n).map_err(|_| build_error("a binding capture exceeds the row's width"))
    };
    Ok(PlaceLayout {
        capture_type: row,
        size: narrow(size)?,
        align: narrow(align)?,
        plain: recipes[row.index()].plain,
    })
}

fn binding(
    ids: &[Identity],
    materialized: &crate::instances::InstanceSet,
    supplied: impl Fn(&hirsel_core_ids::PackageId) -> bool,
) -> Result<link::Binding, NativeStop> {
    let mut found = link::Binding::default();
    for id in ids {
        collect_bindings(
            materialized.get(id).transient_ir()?.as_ref(),
            &supplied,
            &mut found,
        )?;
    }
    Ok(found)
}

pub(in crate::native) fn collect_bindings(
    module: &hirsel_core_ir::Module,
    supplied: impl Fn(&hirsel_core_ids::PackageId) -> bool,
    found: &mut link::Binding,
) -> Result<(), NativeStop> {
    for (i, function) in module.functions.iter().enumerate() {
        if !function.pack_export || function.body.is_none() {
            continue;
        }
        let definition = &module.instances[function.instance.index()].definition.0;
        if !definition
            .package
            .is_toolchain_runner(supplied(&definition.package))
            || definition.modules != ["runner"]
        {
            continue;
        }
        let Some((source, _)) = definition.name.split_once("$pack_export") else {
            continue;
        };
        let row = hirsel_core_ir::FuncId(i as u32);
        let identity = module.code_identity(row);
        if let Some(at) = ACCESSORS.iter().position(|name| *name == source) {
            found.accessors[at] = Some(identity);
            if at == 0 {
                let layout = first_place(module, row)?;
                found.table = (layout.size, layout.align);
                found.table_type = Some(module.closure(layout.capture_type).hash);
            }
        } else if source == "bound_handoff" {
            let input = first_place(module, row)?.capture_type;
            let output = module.signatures[function.signature.index()]
                .dest
                .ok_or_else(|| build_error("serving handoff has no result"))?;
            let handoff = (
                identity,
                module.closure(input).hash,
                module.closure(output).hash,
            );
            if found
                .handoff
                .replace(handoff)
                .is_some_and(|prior| prior != handoff)
            {
                return Err(build_error(
                    "serving factory references conflicting handoffs",
                ));
            }
        } else if let Some((_, operation)) = CANDIDATES.iter().find(|(name, _)| *name == source) {
            let PlaceLayout {
                size,
                align,
                plain,
                capture_type,
            } = first_place(module, row)?;
            found.candidates.push(hirsel_mod::BindingCandidate {
                identity,
                signature: hirsel_core_ir::normal::signature(module, row),
                operation: *operation,
                capture_type: module.closure(capture_type).hash,
                waits: operation.waits(),
                plain,
                adapter: 0,
                size,
                align,
            });
        }
    }
    Ok(())
}

pub(in crate::native) fn local_callables<'a>(
    rows: &'a [(ContentHash, String)],
) -> Vec<link::LocalCallable<'a>> {
    rows.iter()
        .map(|(identity, descriptor)| link::LocalCallable {
            identity: *identity,
            descriptor: descriptor.as_str(),
        })
        .collect()
}

pub(in crate::native) fn merge_bindings(
    found: &mut link::Binding,
    unit: &link::Binding,
) -> Result<(), NativeStop> {
    for (at, accessor) in unit.accessors.iter().enumerate() {
        if accessor.is_some() {
            found.accessors[at] = *accessor;
            if at == 0 {
                found.table = unit.table;
                found.table_type = unit.table_type;
            }
        }
    }
    if let Some(handoff) = unit.handoff
        && found
            .handoff
            .replace(handoff)
            .is_some_and(|prior| prior != handoff)
    {
        return Err(build_error(
            "serving factory references conflicting handoffs",
        ));
    }
    found.candidates.extend_from_slice(&unit.candidates);
    Ok(())
}

pub(in crate::native) fn collect_dev_constructor(
    module: &hirsel_core_ir::Module,
    supplied: impl Fn(&hirsel_core_ids::PackageId) -> bool,
    found: &mut Option<DevConstructor>,
) -> Result<(), NativeStop> {
    use hirsel_core_ir::{Callee, Param, PlaceTy, RtOp, Scalar, Ty};
    for (i, function) in module.functions.iter().enumerate() {
        let Some(body) = &function.body else {
            continue;
        };
        if !function.pack_export {
            continue;
        }
        let definition = &module.instances[function.instance.index()].definition.0;
        if !definition
            .package
            .is_toolchain_runner(supplied(&definition.package))
            || definition.modules != ["runner"]
        {
            continue;
        }
        let Some((source, _)) = definition.name.split_once("$pack_export") else {
            continue;
        };
        if source != DEV_HANDOFF {
            continue;
        }
        if !body.parked_returns.is_empty()
            || body
                .calls
                .iter()
                .any(|call| matches!(call.callee, Callee::Runtime(RtOp::Returnable(_))))
        {
            return Err(build_error("dev candidate constructor must not wait"));
        }
        let signature = &module.signatures[function.signature.index()];
        if signature.never || !signature.results.is_empty() {
            return Err(build_error(
                "dev candidate constructor must return via destination slot",
            ));
        }
        let [
            Param::Address {
                place: PlaceTy::Declared(table_ty),
                loan: hirsel_core_ir::Loan::Mut,
            },
            Param::Value(Ty::Scalar(Scalar::U64)),
            Param::Address {
                place: PlaceTy::Declared(supply_ty),
                loan: hirsel_core_ir::Loan::Mut,
            },
        ] = signature.params.as_slice()
        else {
            return Err(build_error(
                "dev candidate constructor has an invalid ABI signature",
            ));
        };
        let output_ty = signature
            .dest
            .ok_or_else(|| build_error("dev candidate constructor has no result"))?;
        let row = hirsel_core_ir::FuncId(i as u32);
        let candidate = DevConstructor {
            constructor: module.code_identity(row),
            table: module.closure(*table_ty).hash,
            supply: module.closure(*supply_ty).hash,
            output: module.closure(output_ty).hash,
        };
        if found
            .replace(candidate)
            .is_some_and(|prior| prior != candidate)
        {
            return Err(build_error(
                "serving factory references conflicting dev constructors",
            ));
        }
    }
    Ok(())
}

pub(in crate::native) fn merge_dev_constructor(
    found: &mut Option<DevConstructor>,
    unit: Option<DevConstructor>,
) -> Result<(), NativeStop> {
    if let Some(candidate) = unit
        && found
            .replace(candidate)
            .is_some_and(|prior| prior != candidate)
    {
        return Err(build_error(
            "serving factory references conflicting dev constructors",
        ));
    }
    Ok(())
}

pub(in crate::native) fn admit_dev_constructor(
    activation: &hirsel_core_ir::Module,
    adapter: hirsel_core_ir::FuncId,
    handoff: Option<(ContentHash, ContentHash, ContentHash)>,
    dev: DevConstructor,
) -> Result<(), NativeStop> {
    let table = activation.signatures[activation.functions[adapter.index()].signature.index()]
        .dest
        .ok_or_else(|| build_error("a Place activation has no table"))?;
    let table = activation.closure(table).hash;
    if dev.table != table {
        return Err(NativeStop::Entry(
            "dev candidate constructor requires another registration type".into(),
        ));
    }
    let (handoff_id, handoff_table, handoff_output) = handoff.ok_or_else(|| {
        NativeStop::Entry("dev candidate constructor requires an ordinary serving handoff".into())
    })?;
    if handoff_table != dev.table {
        return Err(NativeStop::Entry(
            "dev candidate constructor disagrees with handoff table type".into(),
        ));
    }
    if handoff_output != dev.output {
        return Err(NativeStop::Entry(
            "dev candidate constructor disagrees with handoff output type".into(),
        ));
    }
    if dev.constructor == handoff_id {
        return Err(NativeStop::Entry(
            "dev candidate constructor must be distinct from ordinary handoff".into(),
        ));
    }
    Ok(())
}

pub(in crate::native) fn is_handoff(
    definition: &DefPath,
    supplied: impl Fn(&hirsel_core_ids::PackageId) -> bool,
) -> bool {
    let item = &definition.0;
    item.modules == ["runner"]
        && item.package.is_toolchain_runner(supplied(&item.package))
        && item.name == "bound_handoff"
}

/// PACK-17 at assembly: a Place executable's entry activates its registration
/// and its factory takes that table through the handoff it reaches. A handoff
/// that reads another registration's table is refused here, as the pack host
/// refuses it at installation. `handoffs` are the reached handoff units, each
/// rooted at its first function.
pub(in crate::native) fn admit_handoff<'m>(
    activation: &hirsel_core_ir::Module,
    adapter: hirsel_core_ir::FuncId,
    handoffs: impl IntoIterator<Item = &'m hirsel_core_ir::Module>,
) -> Result<(), NativeStop> {
    let table = activation.signatures[activation.functions[adapter.index()].signature.index()]
        .dest
        .ok_or_else(|| build_error("a Place activation has no table"))?;
    let table = activation.closure(table).hash;
    for handoff in handoffs {
        let input = first_place(handoff, hirsel_core_ir::FuncId(0))?.capture_type;
        if handoff.closure(input).hash != table {
            return Err(NativeStop::Entry(
                "serving factory requires another registration type".into(),
            ));
        }
    }
    Ok(())
}

pub(super) fn dependencies(
    product: &CheckProduct,
    decl: &PackExportDecl,
    roots: &[hirsel_core_ir::FuncId],
    options: &NativeOptions,
    target: Target,
) -> Result<Dependencies, NativeStop> {
    let mut children = hirsel_core_materialize::children(&decl.module, decl.adapter);
    if !children.iter().any(|child| child.function == decl.root) {
        children.extend(hirsel_core_materialize::children_for_functions(
            &decl.module,
            std::iter::once(decl.root),
        ));
    }
    let mut resolver = Resolver::default();
    resolver.add(&children);
    let inputs = crate::native::native_inputs(product, options)?;
    let instances = crate::instances::InstanceSet::compact().for_target(Some(target));
    // Pack module linking supplies explicit local-callable descriptor designations
    // (and activation binding layouts) from the materialized units.
    let mut materialized = instances.materialize_hits();
    let damaged = BTreeSet::new();
    let records = inputs.records.as_ref().map(|records| {
        (
            records,
            crate::instances::Expand {
                prior: None,
                changed: &[],
                damaged: &damaged,
            },
        )
    });
    let ids = crate::instance_walk::collect_instances(
        children.into_iter().map(|child| child.identity),
        options.instances(),
        |id| {
            product.instance_step(
                id,
                options.instances(),
                &mut materialized,
                records,
                &mut resolver,
            )
        },
    )
    .map_err(NativeStop::Instances)?;
    let reached = materialized
        .addresses(&ids, None)
        .ok_or_else(|| build_error("missing export addresses"))?;
    let mut revisions = materialized
        .revisions(&ids, None)
        .ok_or_else(|| build_error("missing export revisions"))?;
    let mut addresses = Vec::new();
    for row in roots {
        let instance = decl
            .module
            .identity(decl.module.functions[row.index()].instance);
        let address = *reached
            .get(&instance)
            .ok_or_else(|| build_error("missing selected instance address"))?;
        revisions.insert(instance, hirsel_core_ir::code_revision(address));
        addresses.push(address);
    }
    let mut items = BTreeSet::new();
    for id in &ids {
        items.extend(materialized.items(id)?.iter().cloned());
    }
    let mut local_callables = decl.module.pack_callable_descriptors();
    for id in &ids {
        local_callables.extend(
            materialized
                .get(id)
                .transient_ir()?
                .pack_callable_descriptors(),
        );
    }
    let (objects, _) = product.emit_instances(&ids, &materialized, &inputs, None, options)?;
    let binding = decl
        .activation
        .map(|_| {
            binding(&ids, &materialized, |package| {
                product.index.supplied_by_toolchain(package)
            })
        })
        .transpose()?;
    Ok(Dependencies {
        objects,
        items,
        revisions,
        addresses,
        binding,
        local_callables,
    })
}

#[test]
fn hosted_serving_entry_and_staging_share_one_handoff() {
    let dir = tempfile::tempdir().unwrap();
    let product = crate::tests::runner_launch_fixture(dir.path(), None);
    let entry = DefPath::from_full("runner@1/runner_launch/hosted").unwrap();
    let reached = product
        .reachable(
            &entry,
            crate::InstanceLimit::fixed(crate::DEFAULT_INSTANCE_LIMIT),
        )
        .unwrap();
    let ids = reached.require().unwrap();
    for name in ["installed_activation", "stage_installed"] {
        let path = DefPath::from_full(&format!("runner@1/runner/{name}")).unwrap();
        assert!(ids.iter().any(|id| id.definition == path), "missing {path}");
    }
    let supplied = |package: &_| product.index.supplied_by_toolchain(package);
    let direct = binding(ids, &reached.materialized, supplied).unwrap();
    let mut merged = link::Binding::default();
    for id in ids {
        let mut unit = link::Binding::default();
        collect_bindings(
            &reached.transient_instance_ir(id).unwrap(),
            supplied,
            &mut unit,
        )
        .unwrap();
        merge_bindings(&mut merged, &unit).unwrap();
    }
    let handoff = direct.handoff.expect("hosted serving needs a handoff");
    assert_eq!(merged.handoff, Some(handoff));
}

#[test]
fn conflicting_handoff_identity_or_types_are_refused() {
    let [id, input, output, other] = [1, 2, 3, 4].map(|byte| ContentHash([byte; 32]));
    let original = (id, input, output);
    let unit = |handoff| link::Binding {
        handoff: Some(handoff),
        ..Default::default()
    };
    merge_bindings(&mut unit(original), &unit(original)).unwrap();
    for conflict in [
        (other, input, output),
        (id, other, output),
        (id, input, other),
    ] {
        assert!(matches!(
            merge_bindings(&mut unit(original), &unit(conflict)),
            Err(NativeStop::Link(message))
                if message == "module: serving factory references conflicting handoffs"
        ));
    }
}

#[test]
fn dev_constructor_binds_unique_abi_and_refuses_conflicts_and_mismatches() {
    let valid_ir = r#"core v1
type t0 = own "BoundTable" send { id: u64 }
type t1 = own "DevCandidateSupply" send { tag: u64 }
type t2 = own "ServingActivation" send { handle: u64 }
sig g0 = (&mut t0, u64, &mut t1) -> () dest t2
sig g1 = () -> () dest t0
inst n0 = runner@1/runner/bound_dev_handoff$pack_export [] []
inst n1 = app@1/main/activate [] []
fn f0 = n0 g0 pack_export {
b0(v0: ptr(place t2), v1: ptr(place t0), v2: u64, v3: ptr(place t1)):
  return
}
fn f1 = n1 g1 {
b0(v0: ptr(place t0)):
  return
}
"#;
    let module = hirsel_core_ir::text::parse(valid_ir).unwrap();
    let mut found = None;
    collect_dev_constructor(&module, |_| true, &mut found).unwrap();
    let dev = found.expect("bound_dev_handoff$pack_export collected");
    assert_eq!(
        dev.constructor,
        module.code_identity(hirsel_core_ir::FuncId(0))
    );
    assert_eq!(dev.table, module.closure(hirsel_core_ir::TypeId(0)).hash);
    assert_eq!(dev.supply, module.closure(hirsel_core_ir::TypeId(1)).hash);
    assert_eq!(dev.output, module.closure(hirsel_core_ir::TypeId(2)).hash);
    let config_digest = ContentHash([5; 32]);
    assert_eq!(
        dev.into_binding(config_digest),
        hirsel_mod::DevBinding {
            config: config_digest,
            constructor: dev.constructor,
            table: dev.table,
            supply: dev.supply,
            output: dev.output,
        }
    );

    // Non-toolchain package is ignored.
    let mut ignored = None;
    collect_dev_constructor(&module, |_| false, &mut ignored).unwrap();
    assert!(ignored.is_none());

    // Valid admission with matching ordinary handoff succeeds.
    let handoff_id = ContentHash([9; 32]);
    let handoff = (handoff_id, dev.table, dev.output);
    admit_dev_constructor(&module, hirsel_core_ir::FuncId(1), Some(handoff), dev).unwrap();

    // Missing ordinary handoff, mismatched table/output, or colliding constructor id all refuse.
    assert!(admit_dev_constructor(&module, hirsel_core_ir::FuncId(1), None, dev).is_err());
    let other = ContentHash([7; 32]);
    assert!(
        admit_dev_constructor(
            &module,
            hirsel_core_ir::FuncId(1),
            Some((handoff_id, other, dev.output)),
            dev,
        )
        .is_err()
    );
    assert!(
        admit_dev_constructor(
            &module,
            hirsel_core_ir::FuncId(1),
            Some((handoff_id, dev.table, other)),
            dev,
        )
        .is_err()
    );
    assert!(
        admit_dev_constructor(
            &module,
            hirsel_core_ir::FuncId(1),
            Some((dev.constructor, dev.table, dev.output)),
            dev,
        )
        .is_err()
    );
    assert!(
        admit_dev_constructor(
            &module,
            hirsel_core_ir::FuncId(1),
            Some(handoff),
            DevConstructor {
                table: other,
                ..dev
            },
        )
        .is_err()
    );

    // Merging identical succeeds; any differing field refuses.
    let mut merged = Some(dev);
    merge_dev_constructor(&mut merged, Some(dev)).unwrap();
    for conflict in [
        DevConstructor {
            constructor: other,
            ..dev
        },
        DevConstructor {
            table: other,
            ..dev
        },
        DevConstructor {
            supply: other,
            ..dev
        },
        DevConstructor {
            output: other,
            ..dev
        },
    ] {
        let mut target = Some(dev);
        assert!(matches!(
            merge_dev_constructor(&mut target, Some(conflict)),
            Err(NativeStop::Link(message))
                if message == "module: serving factory references conflicting dev constructors"
        ));
    }

    // Wrong ABI signature (missing supply param) refuses.
    let wrong_abi = r#"core v1
type t0 = own "BoundTable" send { id: u64 }
type t1 = own "ServingActivation" send { handle: u64 }
sig g0 = (&mut t0, u64) -> () dest t1
inst n0 = runner@1/runner/bound_dev_handoff$pack_export [] []
fn f0 = n0 g0 pack_export {
b0(v0: ptr(place t1), v1: ptr(place t0), v2: u64):
  return
}
"#;
    for operand in ["&mut t0", "&mut t1"] {
        let wrong_loan = valid_ir.replace(operand, &operand.replace("&mut ", "&view "));
        let module = hirsel_core_ir::text::parse(&wrong_loan).unwrap();
        assert!(collect_dev_constructor(&module, |_| true, &mut None).is_err());
    }
    let bad = hirsel_core_ir::text::parse(wrong_abi).unwrap();
    let mut slot = None;
    assert!(collect_dev_constructor(&bad, |_| true, &mut slot).is_err());
}
