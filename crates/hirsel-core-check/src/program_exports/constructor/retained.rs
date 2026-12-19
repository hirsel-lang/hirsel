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
