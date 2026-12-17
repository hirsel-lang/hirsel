use super::*;
use crate::instances::InstanceSet;

type Inputs = BTreeMap<DefPath, Option<ContentHash>>;

// The root is closed. Its checked record fixes every outgoing identity,
// including generic arguments and glue. All instances of one definition
// read the same record and target-specific constant values.
pub(super) fn inputs(reached: &[Identity], set: &InstanceSet) -> Option<Inputs> {
    let mut inputs = BTreeMap::new();
    for id in reached {
        let body = set.get(id);
        if body.is_placement
            || body
                .product
                .as_ref()
                .is_some_and(|p| p.record == ContentHash::default())
        {
            return None;
        }
        inputs.insert(id.definition.clone(), body.own);
    }
    Some(inputs)
}

fn current(product: &CheckProduct, path: &DefPath, own: Option<ContentHash>) -> bool {
    if product.is_foreign(path) || product.check_columns_instance(path).is_err() {
        return false;
    }
    if hirsel_core_front::is_glue(path) {
        return own.is_none();
    }
    let Ok(body) = product.demand_body(path) else {
        return false;
    };
    if body.is_damaged()
        || body.record == ContentHash::default()
        || !body.check.refusals.is_empty()
        || !body.incomplete.is_empty()
        || body.check.function.is_none()
    {
        return false;
    }
    let target = crate::reachability::default_target().into();
    product
        .constant_values(path, &body.check.computed, target)
        .is_ok_and(|values| own == Some(crate::comptime::own_with_values(body.record, &values)))
}

// The enclosing adapter key binds the declaration layout, environment and
// image. Resolve the factory's actual descriptors again even on a shape hit.
fn selection(
    product: &CheckProduct,
    program: &Program,
    place: &PlaceSelection,
    provider: Option<&ExportSelection>,
) -> Option<ContentHash> {
    let mut descriptors = Vec::new();
    for selected in [&place.schema, &place.configure]
        .into_iter()
        .chain(provider)
    {
        let body = product.demand_body(&selected.definition).ok()?;
        if body.is_damaged() || body.record == ContentHash::default() {
            return None;
        }
        descriptors.push((
            body.record,
            program.function_code_identity(&selected.definition)?,
        ));
    }
    hirsel_core_ids::encoding::key(
        "hirsel.dev-startup-constructor.v1",
        &(place, provider, descriptors, &product.native_entry),
    )
    .ok()
}

#[cfg_attr(test, derive(Clone))]
pub(in crate::program_exports) struct Prepared {
    compiler: hirsel_core_ids::CompilerIdentity,
    adapter: Arc<Module>,
    selected: ContentHash,
    inputs: Inputs,
    registration: PackExportDecl,
    bodies: BTreeMap<Identity, PackExportDecl>,
}

impl Prepared {
    pub(super) fn capture(
        product: &CheckProduct,
        program: &Program,
        place: &PlaceSelection,
        registration: &PackExportDecl,
        provider: Option<&ExportSelection>,
        inputs: Inputs,
    ) -> Option<Self> {
        Some(Self {
            compiler: product.compiler,
            adapter: Arc::clone(&registration.module),
            selected: selection(product, program, place, provider)?,
            inputs,
            registration: product.pack_exports[&place.registration].clone(),
            bodies: product.startup_bodies.clone(),
        })
    }

    pub(super) fn restore(
        &self,
        product: &mut CheckProduct,
        program: &Program,
        place: &PlaceSelection,
        registration: &PackExportDecl,
    ) -> bool {
        if self.compiler != product.compiler
            || !Arc::ptr_eq(&self.adapter, &registration.module)
            || !self
                .inputs
                .iter()
                .all(|(path, own)| current(product, path, *own))
        {
            return false;
        }
        let Ok(provider) = provider(product, place) else {
            return false;
        };
        if selection(product, program, place, provider.as_ref()) != Some(self.selected) {
            return false;
        }
        product.startup_bodies.clone_from(&self.bodies);
        product
            .pack_exports
            .insert(place.registration.clone(), self.registration.clone());
        true
    }
}

// Keep only the edited definitions alive while checking the original fixture.
#[cfg(test)]
pub(super) fn edited_bodies(
    mut request: crate::CheckRequest,
    registration: &ExportSelection,
    paths: [DefPath; 2],
) -> [Arc<crate::DefinitionProduct>; 2] {
    let input = request
        .inputs
        .packages
        .iter_mut()
        .flat_map(|p| &mut p.sources)
        .find(|s| s.modules == ["startup_fixture"])
        .unwrap()
        .captured
        .as_mut()
        .unwrap();
    input.bytes = std::str::from_utf8(&input.bytes)
        .unwrap()
        .replace("sessions() -> u64 { 4u64 }", "sessions() -> u64 { 5u64 }")
        .replace(
            "code.describe(record_provider)",
            "code.describe(other_provider)",
        )
        .into();
    let edited = crate::Driver::new(hirsel_compiler_id::IDENTITY)
        .check_pack_exports(
            request,
            std::slice::from_ref(registration),
            &mut crate::Meter::new(false),
        )
        .unwrap();
    assert!(edited.accepted(), "{:?}", edited.diagnostics);
    paths.map(|path| Arc::clone(&edited.definitions[&path]))
}

#[cfg(test)]
pub(super) fn check_edits(
    candidate: &mut CheckProduct,
    program: &Program,
    place: &PlaceSelection,
    edited: [Arc<crate::DefinitionProduct>; 2],
) {
    use crate::meter::trace;
    let base = candidate.clone();
    let mut retained = None;
    trace::begin();
    prepare(candidate, program, Some(&mut retained)).unwrap();
    let mut same = base.clone();
    prepare(&mut same, program, Some(&mut retained)).unwrap();
    assert_eq!(trace::work("startup constructors reused"), 1);
    trace::finish();
    for (id, body) in &candidate.startup_bodies {
        assert!(Arc::ptr_eq(&body.module, &same.startup_bodies[id].module));
    }
    let adapter = |p: &CheckProduct| Arc::clone(&p.pack_exports[&place.registration].module);
    assert!(Arc::ptr_eq(&adapter(candidate), &adapter(&same)));
    drop(same);

    let mut wrong = base.clone();
    wrong
        .native_entry
        .as_mut()
        .unwrap()
        .1
        .as_mut()
        .unwrap()
        .parameters
        .swap(1, 3);
    let refusal = prepare(&mut wrong, program, Some(&mut retained)).unwrap_err();
    assert_eq!(
        refusal.to_string(),
        "startup input runner@1/startup_fixture/Inputs differs from Dir at slot 1"
    );
    drop(wrong);

    let [mut changed, mut swapped] = edited.map(|body| {
        let mut next = base.clone();
        let path = body.definition.clone();
        assert_ne!(body.record, next.definitions[&path].record);
        next.definitions.insert(path, body);
        next
    });
    let frozen = |product: &CheckProduct| {
        let body = &product.startup_bodies[&Identity::plain(place.configure.definition.clone())];
        let (_, module) = hirsel_core_ir::normal::retain(&body.module, body.adapter);
        crate::dev_config::evaluate_startup_frozen_bytes(&module, FuncId(0), Default::default())
            .unwrap()
            .bytes
    };
    prepare(&mut swapped, program, Some(&mut retained.clone())).unwrap();
    let wrapper = |p: &CheckProduct| {
        p.startup_bodies
            .values()
            .find(|f| f.path == path("dev_provider"))
            .unwrap()
            .adapter_hash()
    };
    assert_ne!(wrapper(candidate), wrapper(&swapped));
    prepare(&mut changed, program, Some(&mut retained)).unwrap();
    let updated = frozen(&changed);
    assert_ne!(updated, frozen(candidate));
    let plan = crate::dev_config::StartupPlan::decode(&updated).unwrap();
    assert_eq!(plan.resolve(&[]).unwrap().max_sessions, 5);
}
