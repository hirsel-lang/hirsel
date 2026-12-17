use super::*;
use crate::instances::InstanceBody;

type Inputs = Vec<(DefPath, Option<ContentHash>)>;

pub(super) fn observe(inputs: &mut Option<Inputs>, id: &Identity, body: &InstanceBody) {
    let Some(rows) = inputs else { return };
    if body.is_placement
        || body
            .product
            .as_ref()
            .is_some_and(|p| p.record == ContentHash::default())
    {
        *inputs = None;
        return;
    }
    // The join visits identities in definition order. Specializations share
    // the same checked record and target-specific constant values.
    if let Some((path, own)) = rows.last()
        && *path == id.definition
    {
        if *own != body.own {
            *inputs = None;
        }
        return;
    }
    rows.push((id.definition.clone(), body.own));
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

pub(super) fn selection(
    product: &CheckProduct,
    place: &PlaceSelection,
    descriptors: &[(&ExportSelection, Vec<u8>)],
) -> Option<Vec<u8>> {
    let mut records = Vec::with_capacity(descriptors.len());
    for (selected, _) in descriptors {
        let body = product.demand_body(&selected.definition).ok()?;
        if body.is_damaged() || body.record == ContentHash::default() {
            return None;
        }
        records.push(body.record);
    }
    hirsel_core_ids::encoding::encode_fixed(&(place, descriptors, records, &product.native_entry))
        .ok()
}

#[cfg_attr(test, derive(Clone))]
pub(in crate::program_exports) struct Prepared {
    compiler: hirsel_core_ids::CompilerIdentity,
    adapter: Arc<Module>,
    selected: Vec<u8>,
    inputs: Inputs,
    registration: PackExportDecl,
    bodies: BTreeMap<Identity, PackExportDecl>,
}

impl Prepared {
    pub(super) fn capture(
        product: &CheckProduct,
        place: &PlaceSelection,
        registration: &PackExportDecl,
        selected: Vec<u8>,
        inputs: Inputs,
    ) -> Self {
        Self {
            compiler: product.compiler,
            adapter: Arc::clone(&registration.module),
            selected,
            inputs,
            registration: product.pack_exports[&place.registration].clone(),
            bodies: product.startup_bodies.clone(),
        }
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
        let Some(names) = descriptor_names(program, place, provider.as_ref()) else {
            return false;
        };
        if selection(product, place, &names).as_ref() != Some(&self.selected) {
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
    let mut next = candidate.clone();
    let original = candidate.pack_exports[&place.registration].clone();
    let reset = |next: &mut CheckProduct| {
        next.startup_bodies.clear();
        next.pack_exports
            .insert(place.registration.clone(), original.clone());
    };
    let mut retained = None;
    trace::begin();
    prepare(candidate, program, Some(&mut retained)).unwrap();
    let inputs = &retained.as_ref().unwrap().inputs;
    assert!(inputs.windows(2).all(|pair| pair[0].0 < pair[1].0));
    assert!(inputs.iter().any(|(path, _)| path.0.name == "sessions"));
    assert!(trace::work("startup constructor instances") >= inputs.len() as u64);
    assert_eq!(trace::work("startup descriptor identities"), 3);
    assert_eq!(trace::work("startup constructor joins"), 1);
    assert_eq!(trace::work("startup module copies"), 2);
    assert_eq!(trace::work("startup constructors reused"), 0);
    trace::finish();
    prepare(&mut next, program, None).unwrap();
    assert_eq!(
        next.pack_exports[&place.registration].adapter_hash(),
        candidate.pack_exports[&place.registration].adapter_hash()
    );
    assert_eq!(next.startup_bodies.len(), candidate.startup_bodies.len());
    for (id, body) in &candidate.startup_bodies {
        assert_eq!(next.startup_bodies[id].adapter_hash(), body.adapter_hash());
    }
    reset(&mut next);
    trace::begin();
    prepare(&mut next, program, Some(&mut retained)).unwrap();
    assert_eq!(trace::work("startup constructors reused"), 1);
    assert_eq!(trace::work("startup constructor instances"), 0);
    assert_eq!(trace::work("startup descriptor identities"), 3);
    assert_eq!(trace::work("startup constructor joins"), 0);
    assert_eq!(trace::work("startup module copies"), 0);
    trace::finish();
    for (id, body) in &candidate.startup_bodies {
        assert!(Arc::ptr_eq(&body.module, &next.startup_bodies[id].module));
    }
    let adapter = |p: &CheckProduct| Arc::clone(&p.pack_exports[&place.registration].module);
    assert!(Arc::ptr_eq(&adapter(candidate), &adapter(&next)));
    reset(&mut next);
    next.native_entry
        .as_mut()
        .unwrap()
        .1
        .as_mut()
        .unwrap()
        .parameters
        .swap(1, 3);
    let refusal = prepare(&mut next, program, Some(&mut retained)).unwrap_err();
    assert_eq!(
        refusal.to_string(),
        "startup input runner@1/startup_fixture/Inputs differs from Dir at slot 1"
    );
    reset(&mut next);
    next.native_entry.clone_from(&candidate.native_entry);

    let [sessions, factory] = edited;
    let replace = |next: &mut CheckProduct, body: Arc<crate::DefinitionProduct>| {
        let path = body.definition.clone();
        assert_ne!(body.record, next.definitions[&path].record);
        next.definitions.insert(path, body).unwrap()
    };
    let frozen = |product: &CheckProduct| {
        let body = &product.startup_bodies[&Identity::plain(place.configure.definition.clone())];
        let (_, module) = hirsel_core_ir::normal::retain(&body.module, body.adapter);
        crate::dev_config::evaluate_startup_frozen_bytes(&module, FuncId(0), Default::default())
            .unwrap()
            .bytes
    };
    let original_factory = replace(&mut next, factory);
    prepare(&mut next, program, Some(&mut retained.clone())).unwrap();
    let wrapper = |p: &CheckProduct| {
        p.startup_bodies
            .values()
            .find(|f| f.path == path("dev_provider"))
            .unwrap()
            .adapter_hash()
    };
    assert_ne!(wrapper(candidate), wrapper(&next));
    reset(&mut next);
    replace(&mut next, original_factory);
    replace(&mut next, sessions);
    prepare(&mut next, program, Some(&mut retained)).unwrap();
    let updated = frozen(&next);
    assert_ne!(updated, frozen(candidate));
    let plan = crate::dev_config::StartupPlan::decode(&updated).unwrap();
    assert_eq!(plan.resolve(&[]).unwrap().max_sessions, 5);
}
