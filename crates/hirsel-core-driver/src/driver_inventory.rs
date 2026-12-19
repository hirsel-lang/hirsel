//! The linked image of one checked driver release (DRV-3, DRV-4).
//!
//! Every function the release names (each Public and Host export, each
//! protocol reference and the client producer) is a root of one PACK-3 module,
//! so each is a bindable entry whose PROG-9 descriptor carries the identity
//! bytes and the `code.revision` of its code address. The inventory records
//! the same functions from the check: the identity bytes the check gives each
//! function and the revision of the address its root was linked at. Admission
//! compares the two; neither is read from the other here.
//!
//! The module's header `coreir` root is the code-store hash of the release
//! recipe, so a store opens the recipe at the root the module names.

pub use hirsel_core_check::driver_inventory::*;

use crate::native::NativeOptions;
use crate::prelude::*;
use crate::{CheckProduct, ExportSelection, Meter};
use hirsel_code_admission::code_store::ObjectKind;
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_ir::Identity;
use hirsel_pkg::package_content::DriverContent;

const PROJECTION_DOMAIN: &str = "hirsel.driver-projection.v1";

/// Links a checked driver release through the native module builder.
pub trait DriverLinkProduct {
    /// Link the driver release `link` describes from this product, which was
    /// checked with [`DriverLink::selections`], and build its inventory.
    fn link_driver(
        &self,
        link: &DriverLink<'_>,
        options: &NativeOptions,
        meter: &mut Meter,
    ) -> Result<LinkedDriver, DriverLinkError>;
}

impl DriverLinkProduct for CheckProduct {
    fn link_driver(
        &self,
        link: &DriverLink<'_>,
        options: &NativeOptions,
        meter: &mut Meter,
    ) -> Result<LinkedDriver, DriverLinkError> {
        let (mut image, roots) = self
            .link_pack_image(&link.selections(), options, meter)
            .map_err(DriverLinkError::Native)?;
        let addresses = roots
            .into_iter()
            .map(|(selection, address)| (Identity::plain(selection.definition), address))
            .collect();
        let identity = |path: &DefPath| {
            (self.pack_exports.get(&ExportSelection::plain(path.clone())))
                .and_then(|decl| decl.code_identity.clone())
        };
        let inventory = build_inventory(&CheckedDriver {
            content: link.content,
            producer: link.producer,
            launch: link.launch,
            references: link.references,
            phases: link.phases,
            headers: link.headers,
            unit: link.unit,
            provider_root: link.provider_root,
            identity: &identity,
            addresses: &addresses,
            roots: &|path, slots| {
                let decl = self
                    .pack_exports
                    .get(&ExportSelection::plain(path.clone()))?;
                root_result(decl, slots)
            },
            imports: link.imports,
            projections: &driver_projections(self, link.content, options)?,
        })
        .map_err(DriverLinkError::Inventory)?;
        if let Entry::Hosted { key, .. } = &inventory.entry {
            let launch = inventory.launch.as_ref().expect("checked hosted launch");
            caller_plan(key, launch, options).map_err(DriverLinkError::Native)?;
        }
        let recipe = DriverReleaseRecipe {
            inventory: inventory.clone(),
        }
        .encode()
        .map_err(DriverLinkError::Recipe)?;
        let root = ObjectKind::Recipe.hash(&recipe);
        image.header.coreir = root;
        let module =
            crate::native::module::encode_image(image, meter).map_err(DriverLinkError::Native)?;
        Ok(LinkedDriver {
            inventory,
            recipe,
            root,
            module,
        })
    }
}

/// Bind only the caller's CAP-4 inputs, retaining directory order across
/// the primary and producer. Provider and execution words have other owners.
pub fn caller_plan(
    key: &str,
    launch: &LaunchPlan,
    options: &NativeOptions,
) -> Result<hirsel_core_net::LaunchPlan, crate::NativeStop> {
    use crate::NativeStop;
    use hirsel_core_ids::launch::GrantKind;
    use hirsel_core_ir::normal::EntryParameter;

    let root = launch
        .roots
        .iter()
        .find(|r| r.key == key)
        .filter(|root| root.slots.len() == launch.grants.slots.len())
        .ok_or_else(|| NativeStop::Entry(format!("missing primary launch ABI for {key}")))?;
    let parameters = launch
        .grants
        .slots
        .iter()
        .zip(&root.slots)
        .filter(|(_, abi)| matches!(abi, SlotAbi::Grant { .. }))
        .map(|(slot, _)| {
            Ok(EntryParameter {
                ty: String::from_utf8(slot.ty.0.clone()).map_err(|_| {
                    NativeStop::Entry(format!("invalid grant type for {}", slot.name))
                })?,
                name: slot.name.clone(),
                hub: None,
            })
        })
        .collect::<Result<Vec<_>, NativeStop>>()?;
    let plan = crate::native_entry::launch_plan(key, &parameters, options)?;
    for param in &plan.parameters {
        if !param.is_granted()
            || (param.kind() == GrantKind::Exec
                && param.index as usize >= options.exec_grants.len())
        {
            return Err(NativeStop::Entry(format!("not granted: `{}`", param.name)));
        }
        if param.kind() == GrantKind::Cores && param.index != 0 {
            return Err(NativeStop::Entry(
                "only one Cores input is permitted".into(),
            ));
        }
    }
    Ok(plan)
}

/// The reachability projection digest of each Host export of `content`:
/// the hash of the encoded instance identities its walk reaches, in
/// identity order.
fn driver_projections(
    product: &CheckProduct,
    content: &DriverContent,
    options: &NativeOptions,
) -> Result<Vec<ProjectionDigest>, DriverLinkError> {
    let host = (content.callables.iter()).filter(|(_, c)| c.call == Call::Host);
    host.map(|(key, callable)| {
        let refused = |error: String| DriverLinkError::Reach(format!("{key}: {error}"));
        let reached = product
            .reachable(&callable.path, options.instances())
            .map_err(|error| refused(error.to_string()))?;
        let mut instances = reached
            .instances
            .map_err(|stop| refused(format!("{stop:?}")))?;
        instances.sort();
        instances.dedup();
        let encoded: Vec<Vec<u8>> = (instances.iter())
            .map(hirsel_core_ir::normal::encode_identity)
            .collect();
        let digest = ContentHash::of_parts(PROJECTION_DOMAIN, encoded.iter().map(Vec::as_slice));
        Ok(ProjectionDigest {
            root: key.clone(),
            digest: digest.0,
        })
    })
    .collect()
}

/// The result place of the linked root `decl`, when its PACK-15 adapter takes
/// one word per slot of `slots` and writes a plain two-case value with a
/// one-byte direct tag, so its tag byte is 0 for the first case (`Ok`). A
/// `Cores` grant's word is its borrowed handle, every other slot's a `u64`.
fn root_result(decl: &crate::PackExportDecl, slots: &[SlotAbi]) -> Option<ResultLayout> {
    use hirsel_core_ids::launch::GrantKind;
    use hirsel_core_ir::{Loan, Param, Pointee, Scalar, TokenKind, Ty};
    use hirsel_core_layout::{Encoding, Handle, Layout, TypeRef};
    let module = &decl.module;
    let signature = &module.signatures[module.functions[decl.adapter.index()].signature.index()];
    let word = |param: &Param, slot: &SlotAbi| match (param, slot) {
        (
            Param::Borrow {
                pt,
                loan: Loan::View,
            },
            SlotAbi::Grant { kind, .. },
        ) => {
            *kind == GrantKind::Cores as u8
                && module.pointees.get(pt.index())
                    == Some(&Pointee::Token(TokenKind::Handle(Handle::Cores)))
        }
        (param, _) => *param == Param::Value(Ty::Scalar(Scalar::U64)),
    };
    if signature.params.len() != slots.len()
        || !signature
            .params
            .iter()
            .zip(slots)
            .all(|(param, slot)| word(param, slot))
        || !signature.results.is_empty()
        || !signature.anchors.is_empty()
    {
        return None;
    }
    let result = TypeRef(signature.dest?.0);
    let layouts = hirsel_core_layout::compute(&module.types).ok()?;
    let row = layouts.get(result.index())?;
    let Layout::Fixed(fixed) = &row.layout else {
        return None;
    };
    let tag = fixed.tag?;
    if tag.width != 1 || tag.encoding != Encoding::Direct || fixed.offsets.len() != 2 || !row.plain
    {
        return None;
    }
    Some(ResultLayout {
        size: fixed.size,
        align: fixed.align,
        charge: hirsel_core_layout::charge::round8(row.logical_size?)?,
        tag: tag.offset,
    })
}
